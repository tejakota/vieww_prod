//! Running things: commands, the preview, and the palette.
//!
//! Everything the user starts and then watches.
//!
//! # Why this is a separate file and not a separate type
//!
//! Because it is the same object. `Studio` holds the application's signals in
//! one place deliberately — that is what lets any widget read any of them
//! without a chain of props threaded through the tree, and it is why no widget
//! in the studio owns state of its own. Splitting the *type* would mean
//! inventing ownership boundaries the interface does not have.
//!
//! What was worth splitting is the **code**. An inherent `impl` may be written
//! in as many blocks as it has subjects; `state.rs` had already marked those
//! subjects with comment rules, and this file is one of those rules made
//! structural. Nothing moved between types and no signature changed.
//!
//! # `pub(super)` on the helpers
//!
//! The private helpers below were private *to a file* when there was one file,
//! and several are called from what are now sibling modules. `pub(super)` is
//! that same reachability written down: visible throughout `state` and nowhere
//! else. Nothing here became public, and the crate's outside surface is byte for
//! byte what it was.

use super::*;

impl Studio {
    // ----- Running a command --------------------------------------------

    /// How many commands the Run box remembers.
    pub const RUN_HISTORY: usize = 12;

    /// Start a command in the workspace and stream its output to the panel.
    ///
    /// # This is not a terminal, and saying so is the point
    ///
    /// The prototype gave the bottom panel a Terminal tab. A terminal is a PTY:
    /// a pseudo-terminal pair, a line discipline, escape-sequence parsing, a
    /// grid model, and a keyboard path that can send a `SIGINT`. None of that
    /// is in this repository and none of it is a weekend.
    ///
    /// What *is* in this repository is a task queue that starts child
    /// processes, streams their output line by line, and cancels them —
    /// `crate::task` and `crate::jobs`, already carrying every `cargo` and
    /// `rustfmt` the studio runs. This is that, with the command coming from
    /// the user instead of from a button.
    ///
    /// So: `cargo test`, `git log --oneline`, `ls`, a script — all fine, and
    /// all visible in the Output panel with a cancel on them in Tasks.
    /// Anything interactive — a REPL, `vim`, a password prompt, anything that
    /// wants a `SIGINT` — is not, and the refusal below says which is which
    /// rather than hanging on a process waiting for input that cannot arrive.
    pub fn run_command(&self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        let Some(dir) = self.root.peek().clone() else {
            self.notify("Running a command needs a folder open");
            return;
        };

        // Split on whitespace, honouring double quotes so a path with a space
        // in it is one argument. Not a shell: there is no globbing, no pipes,
        // no redirection and no variable expansion, because implementing a
        // quarter of a shell is how a studio ends up with a command line that
        // works until it does not.
        let Some(parts) = split_command(line) else {
            self.notify("Unbalanced quotes in that command");
            return;
        };
        let Some((program, args)) = parts.split_first() else {
            return;
        };
        if INTERACTIVE.contains(&program.as_str()) {
            self.notify(&format!(
                "{program} wants a terminal, and this is not one \u{2014} run it outside the studio"
            ));
            return;
        }

        let mut spec = crate::task::Spec::new(format!("Run: {line}"), program.clone(), dir);
        spec.args = args.to_vec();
        // Colour codes would arrive as escape sequences and be drawn literally
        // — the same reason the build sets it.
        spec.env
            .push(("CARGO_TERM_COLOR".to_owned(), "never".to_owned()));

        let waker = self.waker.clone();
        let wake = move || {
            use vieww_foundation::task::FrameWaker as _;
            waker.wake();
        };
        self.jobs
            .borrow_mut()
            .start(spec, crate::jobs::Follow::None, wake);
        self.jobs_generation.update(|n| *n = n.wrapping_add(1));

        // Remembered before the panel opens, so the history is right even if
        // the command fails immediately.
        let mut history = (*self.run_history.get()).clone();
        history.retain(|existing| existing != line);
        history.insert(0, line.to_owned());
        history.truncate(Self::RUN_HISTORY);
        self.run_history.set(Rc::new(history));

        self.panel_open.set(true);
        self.panel_tab.set(PanelTab::Output);
    }

    /// Run whatever the Run box holds.
    pub fn run_typed_command(&self) {
        let line = self.run_input.get();
        self.run_command(&line);
    }

    /// Restart the language server.
    ///
    /// # Why this is not just "toggle twice"
    ///
    /// The client could start a server and kill one, and had no way to bring a
    /// dead one back. `rust-analyzer` is OOM-killed on large projects and
    /// crashes on some macro expansions, and when it went the studio said
    /// nothing: diagnostics simply stopped updating, and the last set stayed on
    /// screen looking current. Stale diagnostics presented as live are worse
    /// than none — the user trusts a red underline that is describing code they
    /// have already fixed.
    ///
    /// Stopping first and starting unconditionally is what makes this usable as
    /// the answer to "it has gone quiet", which is the only symptom the user
    /// has to go on.
    pub fn restart_analyzer(&self) {
        let was_running = self.analyzer.borrow().is_some();
        if was_running {
            *self.analyzer.borrow_mut() = None;
            self.analyzer_state.set("off");
        }
        // `toggle_analyzer` now sees a stopped client and starts one.
        self.toggle_analyzer();
        if was_running {
            self.notify("rust-analyzer restarted.");
        }
    }

    /// Open `root` as the workspace: from the picker, a drop, or the welcome
    /// view's recent list.
    ///
    /// The one front door, so that "opened a folder" means the same three
    /// things everywhere — the tree is scanned, the buffers are replaced, and
    /// the workspace goes to the top of the recent list.
    pub fn open_workspace(&self, root: &std::path::Path) {
        // File-operation undo is per workspace (ST-11).
        self.journal
            .set(std::rc::Rc::new(crate::journal::Journal::default()));
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let workspace = Workspace::open(&root);
        if workspace.root.is_none() {
            self.notify(&format!("{} could not be opened", root.display()));
            return;
        }
        self.adopt_workspace(workspace);
        self.remember_workspace(&root);
    }

    /// The size the preview stage frames, honouring the Devices tab.
    ///
    /// Falls back to the platform's own default, which is what the preview did
    /// before the tab existed — so a studio nobody has visited the tab in
    /// behaves exactly as it always has.
    #[must_use]
    pub fn preview_screen_size(&self) -> (f32, f32) {
        let device = self.preview_device();
        (device.width, device.height)
    }

    /// The device the preview is framing, whether or not one was chosen.
    ///
    /// # Why the platform default is a `Device` too
    ///
    /// Three places resolved "chosen device, else platform default" with their
    /// own `match`, and each applied rotation **inside the `Some` arm only**.
    /// So on a studio nobody had opened the Devices tab in — which is every
    /// studio on its first run — the frame could not be rotated at all, and
    /// `toggle_landscape` covered for it by refusing with "Choose a device
    /// first": a dead end reached by pressing Rotate on a preview that was
    /// already the right size to rotate.
    ///
    /// Making the fallback a `Device` removes the special case rather than
    /// duplicating the rotation into it. Every caller now has one, and
    /// `Device::rotated` is applied once, here.
    #[must_use]
    pub fn preview_device(&self) -> Device {
        let device = self.device.get().unwrap_or_else(|| {
            let platform = self.platform.get();
            let (width, height) = platform.screen();
            Device {
                name: platform.label(),
                width,
                height,
                platform,
                // The platform's own screen is its portrait one; `rotated`
                // below is the only thing that turns it.
                landscape: false,
            }
        });
        if self.landscape.get() {
            device.rotated()
        } else {
            device
        }
    }

    /// The metrics the previewed screen is *told*, honouring the Devices tab.
    ///
    /// # Why this is not just `platform.view_metrics()`
    ///
    /// `preview_screen_size` already returns the chosen device's width and
    /// height, but the same code that drew at the chosen size used to publish
    /// `platform.view_metrics()` — the *platform default's* size, DPR and
    /// insets. Pick "Tablet" and the guest laid out at 834×1194 while being
    /// told it was on a 393×852 phone with iPhone insets and DPR 3.0. Rotation
    /// was invisible to `ViewMetrics` for the same reason: the rotated device
    /// and the platform default disagreed.
    ///
    /// This returns metrics whose `size` matches [`preview_screen_size`], whose
    /// DPR follows the chosen device's platform, and whose insets are the
    /// platform's — there is no per-device inset table, and a 360-wide phone
    /// has the same notch as a 430-wide one.
    ///
    /// [`preview_screen_size`]: Self::preview_screen_size
    #[must_use]
    pub fn preview_view_metrics(&self) -> vieww_foundation::ViewMetrics {
        self.preview_device().view_metrics()
    }

    /// Choose a device, and follow it to its platform.
    ///
    /// Choosing "Android tablet" and leaving the previewed tree being told it
    /// is on iOS would be a frame that is the right shape and the wrong
    /// everything-else — `ThemeData::adaptive` branches on the platform, and so
    /// does anything in the screen that asks.
    pub fn choose_device(&self, device: Device) {
        self.device.set(Some(device));
        self.set_platform(device.platform);
        self.notify(&format!("Preview framed at {}", device.size_label()));
    }

    /// Back to the platform's own default size.
    pub fn clear_device(&self) {
        self.device.set(None);
        self.landscape.set(false);
    }

    /// Turn the chosen device on its side.
    /// Turn the previewed device on its side.
    ///
    /// **No longer refuses without a chosen device.** It used to answer
    /// "Choose a device first", because the two functions that resolve the
    /// frame only rotated inside their `Some(device)` arm — so on a studio
    /// whose Devices tab had never been opened, rotating genuinely did nothing
    /// and the message was the honest report of a gap. `preview_device` closes
    /// the gap: the platform's own default is a `Device` like any other, and
    /// rotates like one.
    pub fn toggle_landscape(&self) {
        self.landscape.set(!self.landscape.get());
        let device = self.preview_device();
        self.notify(&format!(
            "{} · {}",
            if self.landscape.peek() {
                "Landscape"
            } else {
                "Portrait"
            },
            device.size_label()
        ));
    }

    /// The multiplier every chrome text size is drawn at.
    ///
    /// One for the ordinary case, so the arithmetic is a no-op on the frames
    /// nobody has asked for larger text.
    #[must_use]
    pub fn ui_scale(&self) -> f32 {
        if self.large_ui.get() {
            LARGE_UI_SCALE
        } else {
            1.0
        }
    }

    /// "Eject to Rust Project": the open Say-only project into the Rust
    /// layout (`crate::layout::eject`).
    ///
    /// Asked twice: the first time says exactly what will happen and arms it;
    /// the second does it. It moves the build files into the project and
    /// removes `app.toml`, which there is no command to undo.
    pub fn eject_to_rust(&self) {
        let Some(root) = self.root.get().as_ref().cloned() else {
            self.notify("Open a Say project first.");
            return;
        };
        if !crate::layout::is_say_only(&root) {
            self.notify(
                "This is already a Rust project — Cargo.toml, build.rs and src/ are yours.",
            );
            return;
        }
        if !self.eject_armed.peek() {
            self.eject_armed.set(true);
            self.notify(
                "Eject moves the build files from .vieww/ into the project, the screens into \
                 src/screens/, and removes app.toml. Run Eject to Rust Project again to do it.",
            );
            return;
        }
        self.eject_armed.set(false);
        match crate::layout::eject(&root) {
            Ok(moved) => {
                self.append_output(
                    std::iter::once(format!("Ejected {} to the Rust layout:", root.display()))
                        .chain(moved.into_iter().map(|line| format!("  {line}")))
                        .collect(),
                );
                self.rescan_tree();
                self.notify("Ejected — Cargo.toml, build.rs and src/ are yours to edit now.");
            }
            Err(error) => {
                self.append_output(vec![format!("Eject refused: {error}")]);
                self.show_output();
            }
        }
    }

    /// The open project (or the file being edited) as a website, in the
    /// machine's own browser.
    ///
    /// The CLI's `preview` is the server — compile, serve the frames, forward
    /// taps — so this starts it beside the studio, at the Browser preset, and
    /// lets it open the browser itself. It keeps serving until the studio's
    /// Tasks panel or the process is stopped; the URL goes to Output either
    /// way, for a machine whose browser did not open.
    pub fn open_in_browser(&self) {
        let target = self
            .root
            .get()
            .as_ref()
            .cloned()
            .or_else(|| self.active().and_then(|buffer| buffer.path.clone()));
        let Some(target) = target else {
            self.notify("Open a project or save the file first — the browser preview serves a file on disk.");
            return;
        };
        let Some(cli) = std::env::current_exe().ok().and_then(|exe| {
            let dir = exe.parent()?.to_path_buf();
            let name = if cfg!(windows) {
                "viewwstudio-cli.exe"
            } else {
                "viewwstudio-cli"
            };
            [dir.join(name), dir.parent()?.join(name)]
                .into_iter()
                .find(|path| path.is_file())
        }) else {
            self.notify("The browser preview needs viewwstudio-cli beside the studio — build it with `cargo build -p viewwstudio --bins`.");
            return;
        };
        let spawned = std::process::Command::new(&cli)
            .arg("preview")
            .arg(&target)
            .args(["--device", "browser"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        match spawned {
            Ok(_) => {
                self.append_output(vec![format!(
                    "Website preview: serving {} at http://localhost:{} — opening your browser.",
                    target.display(),
                    crate::cli::preview::DEFAULT_PORT
                )]);
                self.notify("Opening the website preview in your browser…");
            }
            Err(error) => self.notify(&format!("The browser preview did not start — {error}")),
        }
    }

    /// Say something in the status bar.
    pub fn notify(&self, message: &str) {
        // ST-16: every status-bar message in the interface language.
        let translated = crate::i18n::translate_message(message);
        let message = translated.as_str();
        self.notice.set(Some(message.to_owned()));
    }

    /// Put the sample screen back in the active buffer.
    ///
    /// The one buffer in the application guaranteed to compile and render, and
    /// until this existed, emptying it was irreversible past the end of the
    /// undo stack — which is exactly what happens in the screencast, at which
    /// point nothing the user can do gets a render back.
    ///
    /// Goes through [`Studio::edit`], so it is one undo step like any other
    /// rather than a state change that steps around the history.
    pub fn restore_sample(&self) {
        let Some(buffer) = self.active() else { return };
        let mut value = buffer.value.clone();
        value.text = crate::buffer::SCRATCH.to_owned();
        value.selection = vieww_foundation::TextSelection::collapsed(0);
        value.secondary.clear();
        value.composing = None;
        self.edit(value);
        self.notify("Sample buffer restored. Press Render.");
    }

    /// Put a lesson's source in the active buffer, ready to Render.
    ///
    /// Goes through [`Studio::edit`], like [`Self::restore_sample`], so loading
    /// a lesson is one undo step rather than a state change that steps around
    /// the history. The lesson replaces whatever is in the buffer — same
    /// contract as Restore Sample, because a lesson is a starting point
    /// rather than an insertion.
    pub fn load_lesson(&self, lesson: &crate::lessons::Lesson) {
        // **Say first, Rust a click away.** A lesson with a Say body loads
        // the Say one: the language a newcomer should meet is the lesson's
        // teaching surface, and the Rust it becomes stays under the
        // Generated Rust tab. The Rust body stays one row behind it.
        match lesson.say_body {
            Some(say_body) => {
                self.load_lesson_body(lesson, say_body, crate::language::Language::Say, "say");
            }
            None => self.load_lesson_rust(lesson),
        }
    }

    /// Force the lesson's Rust body, for the link under a Say lesson.
    pub fn load_lesson_rust(&self, lesson: &crate::lessons::Lesson) {
        self.load_lesson_body(lesson, lesson.body, crate::language::Language::Rust, "rs");
    }

    fn load_lesson_body(
        &self,
        lesson: &crate::lessons::Lesson,
        text: &str,
        language: crate::language::Language,
        extension: &str,
    ) {
        let Some(buffer) = self.active() else { return };
        // The buffer's language follows the body, and the tab is renamed to
        // match — a Say lesson in a buffer named `scratch.rs` would run
        // rustc against English. The name is the lesson slug, so every
        // lesson lands under a tab that says what it is.
        let slug = lesson
            .name
            .to_ascii_lowercase()
            .replace([' ', ':', ','], "_");
        let index = self.active_buffer.peek();
        let mut buffers = (*self.buffers.peek()).clone();
        if let Some(slot) = buffers.get_mut(index) {
            slot.name = format!("{slug}.{extension}");
            slot.language = language;
        }
        self.put_buffers(buffers);
        let mut value = buffer.value.clone();
        value.text = text.to_owned();
        value.selection = vieww_foundation::TextSelection::collapsed(0);
        value.secondary.clear();
        value.composing = None;
        self.edit(value);
        let which = if language == crate::language::Language::Say {
            " in Say — the Rust it compiles to is under Generated Rust"
        } else {
            " in Rust"
        };
        self.notify(&format!("Loaded “{}”{which}. Press Render.", lesson.name));
    }

    // ----- live preview ---------------------------------------------------

    /// Accept the live-preview caution and mount the demo.
    pub fn accept_live_preview(&self) {
        self.live_caution.set(false);
        self.live_preview.set(true);
        self.notify("Live preview: drawing live.rs. Render compiles a real screen.");
    }

    /// What the Live Preview should draw right now.
    ///
    /// # Read on every frame, on purpose
    ///
    /// The buffer comes first and the file second. A `live.rs` that is *open in
    /// the editor* is previewed from the text in the editor, so the frame
    /// changes as it is typed and there is nothing to save and no build to wait
    /// for — which is the whole difference between this and `Render`. A
    /// `live.rs` that is not open is read from disk, so the preview still works
    /// on a project whose file nobody has opened.
    ///
    /// Parsing is a scan over a few dozen short lines; doing it per frame costs
    /// less than deciding whether to.
    #[must_use]
    pub fn live_source(&self) -> crate::live::LiveSource {
        use crate::live::LiveSource;

        let Some(root) = self.root.peek().clone() else {
            return LiveSource::Missing;
        };
        let path = crate::livedoc::path_in(&root);

        let open = (*self.buffers.get())
            .iter()
            .find(|buffer| buffer.path.as_deref() == Some(path.as_path()))
            .map(|buffer| buffer.value.text.clone());

        let source = match open {
            Some(text) => text,
            None => match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(_) => return LiveSource::Missing,
            },
        };

        match crate::livedoc::parse(&source) {
            Ok(doc) => LiveSource::Doc(doc),
            Err(error) => LiveSource::Broken(error),
        }
    }

    /// The screen a `mount "…"` names, if it has been rendered this session.
    ///
    /// Resolved against the workspace root, so `live.rs` names files the way the
    /// Explorer shows them.
    #[must_use]
    pub fn live_mount(&self, relative: &str) -> Option<crate::loaded::Preview> {
        let root = self.root.peek().clone()?;
        let path = root.join(relative);
        let mounts = self.live_mounts.borrow();
        mounts
            .get(&path)
            .or_else(|| {
                // Also by file name, so `mount "card_grid.rs"` finds
                // `screens/card_grid.rs` — the flow file should not have to
                // repeat the folder layout to be useful.
                mounts.iter().find_map(|(rendered, preview)| {
                    (rendered.file_name() == std::path::Path::new(relative).file_name())
                        .then_some(preview)
                })
            })
            .cloned()
    }

    /// Every `mount` in `source`, resolved to a rendered screen where there is
    /// one. Keyed by the string the file wrote, so the frame can name the ones
    /// it could not resolve.
    #[must_use]
    pub fn live_mounts_for(
        &self,
        source: &crate::live::LiveSource,
    ) -> std::collections::HashMap<String, crate::loaded::Preview> {
        let mut resolved = std::collections::HashMap::new();
        if let crate::live::LiveSource::Doc(doc) = source {
            for screen in &doc.screens {
                for item in &screen.items {
                    if let crate::livedoc::LiveItem::Mount(file) = item {
                        if let Some(preview) = self.live_mount(file) {
                            resolved.insert(file.clone(), preview);
                        }
                    }
                }
            }
        }
        resolved
    }

    /// Whether this workspace has a `live.rs` at all.
    #[must_use]
    pub fn has_live_file(&self) -> bool {
        self.root
            .peek()
            .as_ref()
            .is_some_and(|root| crate::livedoc::path_in(root).exists())
    }

    /// Write the starter `live.rs` and open it.
    ///
    /// Never overwrites: a file that is already there is opened instead, which
    /// is what somebody who pressed this twice meant both times.
    pub fn create_live_file(&self) {
        let Some(root) = self.root.peek().clone() else {
            self.notify("Open a folder first — live.rs goes at the workspace root.");
            return;
        };
        let path = crate::livedoc::path_in(&root);
        if !path.exists() {
            if let Err(error) = std::fs::write(&path, crate::livedoc::TEMPLATE) {
                self.notify(&format!("Could not write live.rs: {error}"));
                return;
            }
            self.rescan_tree();
        }
        self.open_path(path);
        self.notify("live.rs is open. The Live Preview draws it as you type.");
    }

    /// Cancel the live-preview caution dialog without mounting.
    pub fn cancel_live_preview(&self) {
        self.live_caution.set(false);
    }

    /// Exit the live preview and return to the compiled screen.
    pub fn exit_live_preview(&self) {
        self.live_preview.set(false);
    }

    /// Put the sample `flow.rs` content in the active buffer, ready to click
    /// Render and trigger the live preview.
    pub fn restore_flow(&self) {
        let Some(buffer) = self.active() else { return };
        let mut value = buffer.value.clone();
        value.text = crate::buffer::FLOW_SCRATCH.to_owned();
        value.selection = vieww_foundation::TextSelection::collapsed(0);
        value.secondary.clear();
        value.composing = None;
        self.edit(value);
        self.notify("Flow file loaded. Click Render to start the Live Preview.");
    }

    // ── several devices side by side (ST-21) ────────────────────────────

    /// The matrix a first toggle opens: a phone, a tablet and a desktop.
    #[must_use]
    pub fn default_matrix() -> Vec<Device> {
        ["Phone", "Tablet", "Desktop"]
            .iter()
            .filter_map(|name| Device::ALL.iter().find(|d| d.name == *name).copied())
            .collect()
    }

    /// Open the matrix with the default three devices, or close it.
    pub fn toggle_device_matrix(&self) {
        if self.preview_matrix.peek().is_empty() {
            self.preview_matrix.set(Self::default_matrix());
            self.notify("Preview: several devices");
        } else {
            self.preview_matrix.set(Vec::new());
            self.matrix_synced.borrow_mut().clear();
            self.notify("Preview: one device");
        }
    }

    /// Add the next device (in `Device::ALL` order) the matrix does not
    /// show yet; opens the matrix if it was closed.
    pub fn matrix_add_device(&self) {
        let mut shown = self.preview_matrix.peek();
        if let Some(next) = Device::ALL
            .iter()
            .find(|d| !shown.iter().any(|s| s.name == d.name))
        {
            shown.push(*next);
            self.preview_matrix.set(shown);
        }
    }

    /// Take the `index`th device out of the matrix.
    pub fn matrix_remove_device(&self, index: usize) {
        self.preview_matrix.update(|m| {
            if index < m.len() {
                m.remove(index);
            }
        });
    }

    /// Keep the matrix frames showing **one** state (ST-21): the frames are
    /// separate mounts of the same screen, each with its own elements, so
    /// a tap changes one of them. After every frame, the frame whose state
    /// differs from what they last agreed on is copied into the others,
    /// matched from each frame's `GuestRoot` down —
    /// with the snapshot/restore that carries state across a Render, so
    /// what survives is what that survives (a frame whose layout differs,
    /// a responsive screen on a desktop, skips what does not match).
    /// Returns how many frames were updated.
    pub fn sync_matrix_states(&self, driver: &mut vieww_render::FrameDriver) -> usize {
        if self.preview_matrix.peek().len() < 2 {
            return 0;
        }
        let elements = driver.elements();
        // Each frame's screen, not the frame itself: the device chrome
        // around the screen differs (a desktop has no notch layers), and
        // the snapshot's paths start at the root they are taken from.
        let frames: Vec<_> = elements
            .find_all(crate::ui::preview::MATRIX_FRAME)
            .iter()
            .filter_map(|e| {
                let mut stack = vec![e.id()];
                while let Some(id) = stack.pop() {
                    let el = elements.get(id)?;
                    if el.debug_name() == crate::ui::preview::GUEST_ROOT {
                        return Some(id);
                    }
                    stack.extend(el.children().iter().rev().copied());
                }
                None
            })
            .collect();
        if frames.len() < 2 {
            return 0;
        }
        let snaps: Vec<Vec<(String, String)>> = frames
            .iter()
            .map(|&f| elements.snapshot_states(f))
            .collect();
        let last = self.matrix_synced.borrow().clone();
        if snaps.iter().all(|s| *s == snaps[0]) {
            *self.matrix_synced.borrow_mut() = snaps[0].clone();
            return 0;
        }
        let Some(changed) = snaps.iter().position(|s| *s != last) else {
            return 0;
        };
        let source = snaps[changed].clone();
        let mut updated = 0;
        for (i, &f) in frames.iter().enumerate() {
            if i != changed && snaps[i] != source && elements.restore_states(f, &source) > 0 {
                updated += 1;
            }
        }
        *self.matrix_synced.borrow_mut() = source;
        updated
    }

    // ── performance (ST-09) ─────────────────────────────────────────────

    /// The performance overlay over the previewed screen, on or off.
    pub fn toggle_perf_overlay(&self) {
        let on = !self.perf_overlay.peek();
        self.perf_overlay.set(on);
        if on {
            self.notify("Performance overlay on — one bar per frame, red past the budget.");
        } else {
            self.perf_samples.set(Vec::new());
            self.notify("Performance overlay off.");
        }
    }

    /// What the window's frame hook measured. Ignored while the overlay is
    /// off, so an idle studio is not woken to redraw a graph nobody sees.
    pub fn note_frames(&self, samples: Vec<std::time::Duration>, budget: std::time::Duration) {
        if !self.perf_overlay.peek() {
            return;
        }
        self.perf_budget.set(budget);
        if self.perf_samples.peek() != samples {
            self.perf_samples.set(samples);
        }
    }

    /// Ask for an attribution of the next frame. The frame loop holds the
    /// driver, so it carries this out in [`Self::run_attribution`].
    pub fn request_attribution(&self) {
        if self.preview_screen.peek().is_none() {
            self.notify("Attributing a frame needs a rendered screen — press Render first.");
            return;
        }
        self.attribute_pending.set(true);
        // The rows are annotated in the Inspector, so it opens.
        self.right_open.set(true);
        self.right_tab.set(crate::state::RightTab::Inspector);
    }

    /// Carry out a requested attribution: the previewed screen rendered
    /// alone at its device size and ablated, and every Inspector row's
    /// subtree measured. Returns whether one ran.
    pub fn run_attribution(&self, driver: &mut vieww_render::FrameDriver) -> bool {
        if !self.attribute_pending.replace(false) {
            return false;
        }
        let screen = self.preview_screen.peek().map(|preview| {
            let metrics = self.preview_view_metrics();
            let size = metrics.size;
            let mut alone = vieww_render::FrameDriver::new(size);
            alone.set_root(crate::ui::preview::guest_tree(
                preview.node(),
                metrics,
                vieww_foundation::Accessibility::default(),
                self.platform.peek(),
                self.preview_dark.peek(),
            ));
            alone.draw_frame();
            crate::attribution::breakdown(alone.scene(), size, 3)
        });
        // The rows as the Inspector holds them; captured now if it has not
        // run yet this session.
        self.capture_tree(driver);
        let rows = self.tree_snapshot.borrow().clone();
        let costs = crate::attribution::subtree_costs(driver.renders(), &rows, 200, 2);
        if let Some(screen) = &screen {
            self.notify(&format!("Frame attributed: {}", screen.summary()));
        }
        *self.attribution.borrow_mut() = Some(crate::state::FrameAttribution {
            screen,
            rows: costs,
        });
        self.tree_generation.update(|n| *n = n.wrapping_add(1));
        true
    }
}
