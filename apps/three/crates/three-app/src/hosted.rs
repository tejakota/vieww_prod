//! 3 opened inside a bundle (`vieww_platform_winit::hosted`).

use std::time::Duration;

use vieww::prelude::*;
use vieww_platform_winit::hosted::{Host, Hosted};

use crate::shell;
use crate::state::Ui;

/// Frames while something moves, at the display's own pace.
///
/// A repeating animation nobody reads is what asks for them: the loop then
/// draws on its refresh, as it does for any animation. This was a thread
/// that slept sixteen milliseconds and woke the loop, as `shell::app_for`
/// does for the app on its own — and on two Pixels (2026-12-26) a looping
/// post came out at 17 to 25 frames a second on the GPU path with two
/// milliseconds of frame work: a sleep is as long as the scheduler makes it,
/// and it starts after the frame it follows has finished.
struct Open {
    ui: Ui,
    moving: Option<vieww::element::Animation<f32>>,
}

impl Hosted for Open {
    fn frame(&mut self, driver: &mut FrameDriver) {
        self.ui.on_display(driver.display_period());
        let busy = self.ui.tick_real();
        match (busy, self.moving.is_some()) {
            (true, false) => {
                let run = driver.animation(vieww::animation::Tween::new(0.0_f32, 1.0), Duration::from_secs(1));
                run.repeat(true, Duration::ZERO);
                self.moving = Some(run);
            }
            (false, true) => self.moving = None,
            _ => {}
        }
    }

    fn back(&mut self) -> bool {
        self.ui.back()
    }

    fn visit(&mut self, step: usize) -> Option<&'static str> {
        use crate::state::{Screen, Tab};
        let ui = &self.ui;
        let first = ui.social(|s| s.feed(ui.me, None, 1).first().map(|p| p.post.id));
        Some(match step {
            0 => {
                ui.go_tab(Tab::Explore);
                "explore"
            }
            1 => {
                ui.go_tab(Tab::Activity);
                "activity"
            }
            2 => {
                ui.go_tab(Tab::Profile);
                "profile"
            }
            3 => {
                ui.go_tab(Tab::Home);
                "home"
            }
            4 => {
                if let Some(post) = first {
                    ui.push(Screen::Comments(post));
                }
                "comments"
            }
            6 => {
                if let Some(post) = first {
                    ui.open_viewer(post);
                }
                "viewer"
            }
            5 | 7 => {
                ui.back();
                "back"
            }
            _ => return None,
        })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.ui.tilt.stop();
    }
}

/// The store would not open: say so, where the app would have been.
struct Failed;

impl Hosted for Failed {}

/// Open the app on `driver`, with its store in the host's folder.
pub fn open(driver: &mut FrameDriver, host: Host) -> Box<dyn Hosted> {
    let (store, me) = match shell::open(&host.dir.join("three-store")) {
        Ok(opened) => opened,
        Err(error) => {
            driver.set_root(Center::new().child(Text::new(format!("3 could not open its store: {error}"))));
            return Box::new(Failed);
        }
    };
    let ui = shell::mount(driver, store, me);
    ui.start_sample();
    if driver.quality().ambient_motion {
        ui.tilt.listen(&*vieww_platform_winit::sensors::device());
    }
    let _ = host.waker;
    Box::new(Open { ui, moving: None })
}
