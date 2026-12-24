//! DECLARE: the interview that turns words into a confirmed blueprint.
//!
//! The Interviewer is a model with two tools: `propose_blueprint`, and
//! `ask_person` (one question with choices, shown as a card to tap). A
//! small model gets the guided steps instead of `propose_blueprint`
//! (`crate::guided`): it builds the plan in checked pieces and never writes
//! the KDL itself.
//! Wright — not the model — validates every proposal (parse, validate,
//! compile) and sends the errors back in plain words until it is valid.
//! Then the Confirm Gate shows the person the summary GENERATED FROM THE
//! BLUEPRINT BY CODE (`wright_core::confirm`), and only a "yes" writes
//! `blueprint.kdl`. A model can propose; it cannot describe permissions,
//! and it cannot confirm.
//!
//! The conversation is driven through [`InterviewIo`], so the terminal,
//! the UI and tests all run the same loop.

use std::path::Path;

use wright_core::blueprint::{canon, parse, validate, Blueprint};
use wright_core::compiler;
use wright_core::confirm::{self, Line};
use wright_core::palette::PALETTE;
use wright_core::wire::json::Value;

pub use crate::guided::Question;
use crate::guided::{self, Draft, Guidance};
use wright_runtime::config::{Config, ProviderEntry};
use wright_runtime::local;
use wright_runtime::models::{self, Block, CompletionRequest, Endpoint, Message, Role, ToolDef};
use wright_runtime::net::NetConfig;
use wright_runtime::secrets::{self, SecretValue};
use wright_runtime::store::{write_atomic, Store};

/// How the interview talks to a person.
pub trait InterviewIo {
    /// Show the Interviewer's words.
    fn say(&mut self, text: &str);
    /// Ask the person for their next message. None = they left.
    fn ask(&mut self) -> Option<String>;
    /// Show the Confirm Gate summary; true = confirmed.
    fn confirm(&mut self, lines: &[Line]) -> bool;
    /// What the Interviewer is doing while you wait ("Thinking", "Checking
    /// the draft plan", a first-use model download). Shown until the next
    /// `say`; nothing by default.
    fn working(&mut self, _what: &str) {}
    /// The Interviewer's words so far, while it is still writing them (the
    /// whole text each time, not the new part). Nothing by default.
    fn partial(&mut self, _so_far: &str) {}
    /// The model's thinking so far on this turn (the whole text each time),
    /// for a model that thinks before it answers. Shown while you wait; a
    /// front end may keep it with the reply it led to. Nothing by default.
    fn thinking(&mut self, _so_far: &str) {}
    /// Which model answers, and where its words come from: the provider's
    /// name, its base URL and its `reasoning=` effort, if one is set.
    /// Called once, before the first reply, and again if that ever
    /// changes. Nothing by default.
    fn endpoint(
        &mut self,
        _model: &str,
        _provider: &str,
        _base_url: &str,
        _reasoning: Option<&str>,
    ) {
    }
    /// The conversation so far, when this interview picks one up (a session
    /// reopened from Saved): `(you, text)`, oldest first. The next `ask` is
    /// what comes after it.
    fn earlier(&mut self) -> Vec<(bool, String)> {
        Vec::new()
    }
    /// Ask the person one question with choices. The window shows a card
    /// to tap; this default writes it as a numbered list and takes a
    /// number or words back. None = they left.
    fn clarify(&mut self, q: &Question) -> Option<String> {
        let mut text = q.text.clone();
        for (i, o) in q.options.iter().enumerate() {
            text.push_str(&format!("\n  {}. {o}", i + 1));
        }
        self.say(&text);
        let a = self.ask()?;
        Some(answer_from(q, &a))
    }
}

/// A typed answer to a question: "2" or "1, 3" pick choices; anything else
/// is the person's own words.
pub fn answer_from(q: &Question, typed: &str) -> String {
    let picks: Option<Vec<&str>> = typed
        .split([',', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            w.parse::<usize>()
                .ok()
                .and_then(|n| q.options.get(n.wrapping_sub(1)))
                .map(String::as_str)
        })
        .collect();
    match picks {
        Some(p) if !p.is_empty() => p.join(", "),
        _ => typed.trim().to_string(),
    }
}

const FORMAT_REFERENCE: &str = r#"
BLUEPRINT FORMAT (KDL dialect; one node per line; strings in double quotes)
The names and values below are placeholders showing the SHAPE only. Name agents for their job,
and use only what the person asked for: no schedule, delivery channel or extra agent they did not ask for.

meta { name "Project name" format 1 }
intent { summary "One sentence in the person's words." confirmed "" }
project { language "python" }            // python | node | react | rust | shell | none
agent <AgentName> {                      // one card per job; a name for that job, then fields:
  goal "One sentence: what this agent does."
  model tier="cheap"                     // cheap | quality
  tools "files-read"                     // one line per tool, from the palette below
  in "<input file>"                      // artifacts it reads (made by an upstream agent); omit if none
  out "<output file>"                    // artifacts it writes (plain file names, e.g. report.md)
  approval "before-send"                 // ONLY for agents that send/post outside this machine
  permissions files-read=true            // files-read files-write network shell spawn; all default false
}
edge from="<AgentName>" to="<NextAgent>" // NextAgent runs after AgentName and receives its outputs
chips { logging on tests on }            // add  scheduling cron="..." tz="..."  ONLY if the person asked for a schedule
guardrails { budget per-firing=500000 daily=3000000 wall-clock 900 max-turns 60 }   // budgets in micro-USD; wall-clock seconds and max-turns cover the whole firing, all agents together
deliverable kind="file" {                // what is delivered, as the person said it: file | message | email | ...
  check "What must be true when it is done."
  accept "One concrete promise a test can check."   // 1-3 lines; each becomes a check the Reviewer enforces
}
models { tier cheap prefer="model-id" fallback="model-id" tier quality prefer="model-id" fallback="model-id" }

edge from="<AgentName>" to="<NextAgent>" out="<file>" in="<file>" schema="json-array"   // a typed hand-off (json-object | json-array | text | csv | any)

Rules: every tool's capability must be granted in permissions; every `in` must be produced
by an agent connected by edges; secrets are chips { secrets name="keychain:path" } — never values.
Write `accept` lines for what the person cares about: they read them as promises before anything runs.
Each `accept` line states the actual requirement in checkable words — never a placeholder like
$X.XX, "product Y" or "Z units"; a test cannot check a blank.
An agent that holds private data, untrusted input AND an outbound channel needs `approval "before-send"`.
"#;

fn system_prompt(models_hint: &str, config: &Config) -> String {
    let home = wright_runtime::config::wright_home();
    // A policy that wants Wright's agents as shipped gets the Interviewer
    // as shipped too, rather than an interview that cannot start.
    let prompt = if crate::org::stock_agents_required() {
        wright_agents::spec(compiler::SystemKind::Interviewer)
            .prompt
            .to_string()
    } else {
        wright_agents::prompt_in(compiler::SystemKind::Interviewer, Some(&home)).0
    };
    let mut tools = String::from("\nTOOL PALETTE\n");
    for t in PALETTE.iter().filter(|t| {
        !["write-output", "worker", "mcp-call", "command"].contains(&t.name)
            && t.implemented
            && config.tool_on(t.name)
    }) {
        tools.push_str(&format!("- {}: {}\n", t.name, t.summary));
    }
    if !config.commands.is_empty() {
        tools.push_str(
            "\nTHE PERSON'S OWN COMMANDS (give one with `commands \"name\"` on a card)\n",
        );
        for c in &config.commands {
            tools.push_str(&format!(
                "- {}: {}\n",
                c.name,
                if c.summary.is_empty() {
                    &c.run
                } else {
                    &c.summary
                }
            ));
        }
    }
    format!(
        "{}\n{FORMAT_REFERENCE}{tools}{}\nUse these model ids in the models section unless told otherwise: {models_hint}.\nWhen you need a decision from the person, call ask_person with one short question and 2-4 choices. If the request is already clear, propose immediately.",
        prompt,
        hands_on_this_machine(config)
    )
}

/// The Interviewer's instructions in guided mode: short, concrete, and
/// about the step tools only — a small model follows ten lines, not a
/// format reference.
fn guided_prompt(draft: &Draft) -> String {
    format!(
        "You are Wright's Interviewer. You turn what a person wants into a plan of agents that will do it.\n\
\n\
How you work:\n\
1. If something only the person can decide is unclear (what goes in, what comes out, when it runs), ask with ask_person: one short question with 2-4 short choices. Never ask about technology.\n\
2. Build the plan with the step tools, one call at a time: set_project, then add_agent for each job (usually 1-4 agents; later ones list the earlier ones in `after`), set_schedule only if it should run on a schedule, set_done, then finish_plan.\n\
3. Every step answers with the plan so far. Trust that answer over your memory. If a step is refused, read why and fix exactly that.\n\
\n\
Rules: use only the tools in the add_agent list ({}). Give an agent no tools when it only thinks or writes. Never invent facts about the person's systems, files or accounts — ask. Keep your own words to one or two short sentences.",
        draft.tools.join(", ")
    )
}

/// The external agents and MCP servers this machine actually has — so the
/// Interviewer can offer them, and never invents one that is not there.
pub fn hands_on_this_machine(config: &Config) -> String {
    let workers: Vec<String> = config
        .workers
        .iter()
        // Ready, not merely installed: a worker on PATH with no sign-in
        // fails its step with "not logged in" — never offer one.
        .filter_map(|w| {
            wright_tools::worker::readiness(w)
                .ok()
                .map(|p| format!("- {} (runs {})", w.name, p.display()))
        })
        .collect();
    let mut out = String::from("\nWORKERS ON THIS MACHINE (external coding agents)\n");
    if workers.is_empty() {
        out.push_str("None are installed. Never write a `worker` line.\n");
    } else {
        out.push_str(&workers.join("\n"));
        out.push_str(
            "\nWhen one step is substantial coding inside the project — write a program, change code, make failing tests pass — \
hand that step to a worker instead of a plain agent:\n\
agent Coder {\n  goal \"One sentence: the code to write and what done looks like.\"\n  worker \"<name from the list>\"\n  worker-files \"src/\"              // the folders it may change; as narrow as works\n  out \"report.md\"                  // optional\n  approval \"before-send\"            // required: a worker sends the project copy to its own vendor\n  permissions files-read=true files-write=true spawn=true network=true\n}\n\
Its work is still checked by Wright's tests and Reviewer. Use a worker only for coding; a plain agent does the rest. \
Say in your summary that the step goes to that worker, so the person knows.\n",
        );
    }
    if !config.mcp_servers.is_empty() {
        out.push_str("\nMCP SERVERS ON THIS MACHINE (pinned)\n");
        for m in &config.mcp_servers {
            out.push_str(&format!("- {}\n", m.name));
        }
        out.push_str(
            "An agent may use one with `mcp server=\"<name>\" allow=\"<tool>,<tool>\"` — list only the tools it needs; \
its answers count as untrusted input.\n",
        );
    }
    out
}

fn propose_tool() -> ToolDef {
    ToolDef {
        name: "propose_blueprint".into(),
        description: "Propose the complete blueprint (KDL text). Returns VALID, or the problems to fix.".into(),
        schema: r#"{"type":"object","properties":{"kdl":{"type":"string","description":"The complete blueprint"}},"required":["kdl"]}"#.into(),
    }
}

/// Check a proposal: Ok(blueprint) or the problems, in words.
pub fn check_proposal(kdl: &str) -> Result<Blueprint, String> {
    let bp = parse::blueprint(kdl).map_err(|e| format!("It does not parse: {e}"))?;
    validate::validate(&bp).map_err(|errs| format!("It is not valid:\n- {}", errs.join("\n- ")))?;
    compiler::compile(&bp).map_err(|e| format!("It does not compile: {e}"))?;
    let blanks: Vec<String> = bp
        .deliverables
        .iter()
        .flat_map(|d| d.accept.iter())
        .filter(|a| has_placeholder(a))
        .map(|a| format!("\"{a}\""))
        .collect();
    if !blanks.is_empty() {
        return Err(format!(
            "It is not checkable: these promises hold placeholders instead of the requirement (write what must actually be true; a test cannot check a blank):\n- {}",
            blanks.join("\n- ")
        ));
    }
    Ok(bp)
}

/// A promise copied from a template rather than written for this plan:
/// `$X.XX`, `$X`, `N.NN`, or a lone capital X, Y, Z or N standing in for
/// a value ("product Y with Z units"). A real promise names the
/// requirement; a blank cannot be tested.
fn has_placeholder(promise: &str) -> bool {
    let words: Vec<&str> = promise
        .split(|c: char| c.is_whitespace() || ",;:()=\"'".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    words.iter().any(|w| {
        let w = w.trim_end_matches(['.', '!', '?']);
        let core = w.trim_start_matches('$');
        matches!(
            core,
            "X" | "Y" | "Z" | "N" | "XX" | "X.XX" | "N.NN" | "X.X" | "..."
        ) || core.chars().all(|c| c == 'X' || c == '.') && core.contains('X') && core.len() > 1
    })
}

/// [`check_proposal`], and the organization's policy: a plan the policy
/// would refuse at firing is sent back now, so the Interviewer drafts
/// within the rules instead of the person finding out later.
pub fn check_proposal_with(kdl: &str, config: &Config) -> Result<Blueprint, String> {
    let bp = check_proposal(kdl)?;
    crate::org::machine_check(&bp, config).map_err(|e| format!("It cannot run here: {e}"))?;
    crate::org::enforce(&bp, config).map_err(|e| format!("It breaks the rules: {e}"))?;
    Ok(bp)
}

/// The Interviewer's model, provider and key: the configured one, or the
/// built-in model when that one has no provider or no key (and fallback
/// is on), with a word to the person about it.
fn interview_endpoint<'c>(
    config: &'c Config,
    io: &mut dyn InterviewIo,
) -> Result<(String, &'c ProviderEntry, Option<SecretValue>), String> {
    let model = config.interview_model.clone();
    let problem = match config.provider_for(&model) {
        None => format!(
            "no provider is configured for the interview model '{model}' ({})",
            config.source
        ),
        Some(entry) => match &entry.key {
            None => return Ok((model, entry, None)),
            Some(r) => match secrets::resolve(r) {
                Ok(k) => return Ok((model, entry, Some(k))),
                Err(e) => format!("the interview model '{model}' needs a key: {e}"),
            },
        },
    };
    match config.builtin_text() {
        Some(entry) if config.falls_back_to_builtin() && local::available() => {
            io.say(&format!("({problem}. Using the built-in model {} on this machine instead; add a key in Settings for a stronger interviewer.)", local::TEXT_MODEL));
            Ok((local::TEXT_MODEL.to_string(), entry, None))
        }
        _ => Err(problem),
    }
}

/// The messages to start from: an earlier conversation (if any), then
/// `next` from you. Turns alternate and start with you, so neighbours from
/// the same side are joined and a conversation that opened with Wright gets
/// a short note in front.
fn resumed(earlier: &[(bool, String)], next: String) -> Vec<Message> {
    let mut turns: Vec<(bool, String)> = Vec::new();
    for (you, text) in earlier
        .iter()
        .map(|(y, t)| (*y, t.trim()))
        .filter(|(_, t)| !t.is_empty())
        .chain([(true, next.trim())])
    {
        match turns.last_mut() {
            Some((side, joined)) if *side == you => {
                joined.push_str("\n\n");
                joined.push_str(text);
            }
            _ => turns.push((you, text.to_string())),
        }
    }
    if turns.first().is_some_and(|(you, _)| !you) {
        turns.insert(
            0,
            (true, "(We are picking up an earlier conversation.)".into()),
        );
    }
    turns
        .into_iter()
        .map(|(you, text)| {
            if you {
                Message::user_text(text)
            } else {
                Message {
                    role: Role::Assistant,
                    blocks: vec![Block::Text(text)],
                }
            }
        })
        .collect()
}

/// Run the interview. On confirmation, writes `blueprint.kdl` into
/// `project_dir` (and commits it to the store) and returns it.
pub fn interview(
    project_dir: &Path,
    config: &Config,
    io: &mut dyn InterviewIo,
) -> Result<Option<Blueprint>, String> {
    let (model, entry, key) = interview_endpoint(config, io)?;
    io.endpoint(
        &model,
        &entry.name,
        &entry.base_url,
        entry.reasoning.as_deref(),
    );
    let client = entry.client();
    let net = NetConfig::from_env();
    let mut call = |req: &CompletionRequest, on_delta: &mut dyn FnMut(&models::Delta)| {
        let ep = [Endpoint {
            model: req.model.clone(),
            provider: client.as_ref(),
            api_key: key.as_ref().map(|k| k.expose().to_string()),
        }];
        let mut on_retry = |_: &str| {};
        models::call(&ep, req, &net, 3, on_delta, &mut on_retry)
    };
    interview_with(project_dir, config, io, &model, &mut call)
}

/// How the interview reaches its model: one completion per call. The real
/// one goes through providers and retries; tests script one.
pub type ModelCall<'a> = dyn FnMut(
        &CompletionRequest,
        &mut dyn FnMut(&models::Delta),
    ) -> Result<models::CompletionResponse, String>
    + 'a;

/// The interview loop, with the model behind `call`.
pub fn interview_with(
    project_dir: &Path,
    config: &Config,
    io: &mut dyn InterviewIo,
    model: &str,
    call: &mut ModelCall<'_>,
) -> Result<Option<Blueprint>, String> {
    let model = model.to_string();
    let setting = Guidance::parse(&config.interview_guided).unwrap_or_default();
    let is_guided = guided::needs_guidance(&model, setting);
    let mut draft = Draft::new(Draft::offered_tools(&config.tools_off));

    let earlier = io.earlier();
    let first = match io.ask() {
        Some(t) if !t.trim().is_empty() => t,
        _ => return Ok(None),
    };
    let mut req = CompletionRequest::new(model.clone());
    if is_guided {
        req.system = guided_prompt(&draft);
        req.tools = draft.step_tools();
        // Small models wander when hot.
        req.temperature = Some(0.2);
    } else {
        req.system = system_prompt(&model, config);
        req.tools = vec![propose_tool()];
    }
    req.tools.push(guided::ask_tool());
    req.messages = resumed(&earlier, first);

    let mut proposal: Option<Blueprint> = None;
    // WR-19: how hard the format was for this model.
    let mut stats = InterviewStats {
        model: model.clone(),
        ..InterviewStats::default()
    };
    let base_system = req.system.clone();
    for _turn in 0..40 {
        stats.turns += 1;
        io.working("Thinking");
        io.thinking("");
        let mut so_far = String::new();
        let mut thought = String::new();
        let resp = {
            let io = &mut *io;
            let mut on_delta = |d: &models::Delta| match d {
                models::Delta::Text(t) => {
                    so_far.push_str(t);
                    io.partial(so_far.trim_start());
                }
                models::Delta::ToolStarted(name)
                    if name == "propose_blueprint" || name == "finish_plan" =>
                {
                    io.working("Drafting the plan")
                }
                models::Delta::ToolStarted(name) if name == "ask_person" => {
                    io.working("Writing a question")
                }
                models::Delta::ToolStarted(name)
                    if name.starts_with("add_")
                        || name.starts_with("set_")
                        || name.ends_with("_agent") =>
                {
                    io.working("Shaping the plan")
                }
                models::Delta::ToolStarted(_) => {}
                models::Delta::Status(s) => io.working(s),
                models::Delta::Thinking(t) => {
                    thought.push_str(t);
                    io.thinking(thought.trim_start());
                }
            };
            call(&req, &mut on_delta)?
        };
        req.messages.push(Message {
            role: Role::Assistant,
            blocks: resp.blocks.clone(),
        });
        let text = resp.text();
        if !text.trim().is_empty() {
            io.say(text.trim());
        }
        let uses = resp.tool_uses();
        if !uses.is_empty() {
            let mut results = Vec::new();
            for (id, name, input) in uses {
                let content = if name == "ask_person" {
                    match guided::parse_question(input) {
                        Err(e) => e,
                        Ok(q) => {
                            stats.questions += 1;
                            match io.clarify(&q) {
                                Some(a) => format!("The person answered: {a}"),
                                None => return Ok(None),
                            }
                        }
                    }
                } else if is_guided {
                    match guided_step(&mut draft, name, input, &model, config, &mut stats) {
                        Ok((text, bp)) => {
                            if let Some(bp) = bp {
                                proposal = Some(bp);
                            }
                            text
                        }
                        Err(e) => {
                            stats.rejected += 1;
                            format!("REFUSED: {e}")
                        }
                    }
                } else if name != "propose_blueprint" {
                    format!("Unknown tool '{name}'. Use propose_blueprint or ask_person.")
                } else {
                    io.working("Checking the draft plan");
                    stats.proposals += 1;
                    match check_proposal_with(input.str_of("kdl").unwrap_or(""), config) {
                        Ok(bp) => {
                            proposal = Some(bp);
                            stats.failed_in_a_row = 0;
                            req.system.clone_from(&base_system);
                            "VALID. Wright will now show the person the summary.".into()
                        }
                        Err(problems) => {
                            proposal = None;
                            stats.rejected += 1;
                            stats.failed_in_a_row += 1;
                            // After three misses in a row the last error moves
                            // into the system prompt, where small models weigh
                            // it more than a tool result.
                            if stats.failed_in_a_row >= STRICT_AFTER {
                                req.system = format!("{base_system}{}", strict_hint(&problems));
                            }
                            problems
                        }
                    }
                };
                results.push(Block::ToolResult {
                    id: id.to_string(),
                    is_error: content.starts_with("REFUSED")
                        || (!is_guided
                            && name == "propose_blueprint"
                            && !content.starts_with("VALID")),
                    content,
                });
            }
            req.messages.push(Message {
                role: Role::User,
                blocks: results,
            });
            continue;
        }
        // The Interviewer finished a turn without a tool call.
        if let Some(bp) = proposal.take() {
            let graph = compiler::compile(&bp)?;
            let lines = confirm::summary(&bp, &graph);
            if io.confirm(&lines) {
                let bp = write_confirmed(project_dir, bp)?;
                record_stats(project_dir, &stats);
                return Ok(Some(bp));
            }
            io.say("What should change?");
        }
        match io.ask() {
            Some(t) if !t.trim().is_empty() => req.messages.push(Message::user_text(t)),
            _ => return Ok(None),
        }
    }
    Err("the interview went on too long without a confirmed blueprint".into())
}

/// One guided step. Ok: what the model reads next, and the blueprint when
/// `finish_plan` produced a valid one.
fn guided_step(
    draft: &mut Draft,
    name: &str,
    input: &Value,
    model: &str,
    config: &Config,
    stats: &mut InterviewStats,
) -> Result<(String, Option<Blueprint>), String> {
    if name != "finish_plan" {
        return draft.apply(name, input).map(|t| (t, None));
    }
    stats.proposals += 1;
    let missing = draft.missing();
    if !missing.is_empty() {
        return Err(format!("not finished yet: {}.", missing.join("; ")));
    }
    let models_hint = if model == local::TEXT_MODEL {
        ""
    } else {
        model
    };
    let kdl = draft.to_kdl(models_hint);
    match check_proposal_with(&kdl, config) {
        Ok(bp) => Ok((
            "VALID. Wright will now show the person the plan. Say one short sentence about it."
                .into(),
            Some(bp),
        )),
        // Wright wrote the KDL, so what is left is a choice the model made
        // (two agents feeding each other, a schedule that never fires):
        // say it in the plan's terms, not the format's.
        Err(e) => Err(e.replace("It is not valid:", "The plan does not work yet:")),
    }
}

/// Misses in a row before the format hint moves into the system prompt.
const STRICT_AFTER: u32 = 3;

/// What one interview took (WR-19): turns, proposals, how many Wright
/// rejected. Appended to `<store>/interviews.jsonl` when a blueprint is
/// confirmed, so a slow model shows up as a number, not an impression.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InterviewStats {
    /// Questions asked with `ask_person`.
    pub questions: u32,
    /// The Interviewer's model.
    pub model: String,
    /// Model turns taken.
    pub turns: u32,
    /// Blueprints proposed.
    pub proposals: u32,
    /// Proposals Wright refused.
    pub rejected: u32,
    failed_in_a_row: u32,
}

/// The system-prompt addition after repeated invalid proposals.
fn strict_hint(last_error: &str) -> String {
    let short: String = last_error.chars().take(1500).collect();
    format!(
        "\n\nSTRICT FORMAT: your last proposals were refused. Call propose_blueprint with the COMPLETE blueprint as KDL in the `kdl` field, exactly in the format above, nothing else. Fix this first:\n{short}"
    )
}

fn record_stats(project_dir: &Path, stats: &InterviewStats) {
    use wright_core::wire::json::{self, Value};
    let Ok(store) = Store::open(project_dir) else {
        return;
    };
    let line = json::to_string(&Value::obj(vec![
        ("at_ms", Value::int(wright_core::events::now_ms() as i64)),
        ("model", Value::str(stats.model.clone())),
        ("turns", Value::int(i64::from(stats.turns))),
        ("proposals", Value::int(i64::from(stats.proposals))),
        ("rejected", Value::int(i64::from(stats.rejected))),
        ("questions", Value::int(i64::from(stats.questions))),
    ]));
    let path = store.root().join("interviews.jsonl");
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    text.push_str(&line);
    text.push('\n');
    let _ = write_atomic(&path, text.as_bytes());
}

/// Every recorded interview for this project, oldest first (WR-19).
#[must_use]
pub fn interview_history(project_dir: &Path) -> Vec<InterviewStats> {
    use wright_core::wire::json;
    let Ok(store) = Store::open(project_dir) else {
        return Vec::new();
    };
    let text = std::fs::read_to_string(store.root().join("interviews.jsonl")).unwrap_or_default();
    text.lines()
        .filter_map(|l| json::parse(l).ok())
        .map(|v| {
            let n = |k: &str| {
                v.get(k)
                    .and_then(json::Value::as_u64)
                    .and_then(|x| u32::try_from(x).ok())
                    .unwrap_or(0)
            };
            InterviewStats {
                model: v.str_of("model").unwrap_or("").to_owned(),
                turns: n("turns"),
                proposals: n("proposals"),
                rejected: n("rejected"),
                questions: n("questions"),
                failed_in_a_row: 0,
            }
        })
        .collect()
}

/// Stamp, write and commit a confirmed blueprint.
pub fn write_confirmed(project_dir: &Path, mut bp: Blueprint) -> Result<Blueprint, String> {
    std::fs::create_dir_all(project_dir).map_err(|e| format!("{}: {e}", project_dir.display()))?;
    let store = Store::open(project_dir)?;
    let version = store.blueprint_history().len() + 1;
    bp.intent.confirmed = format!("v{version}");
    if bp.meta.created.is_empty() {
        bp.meta.created =
            wright_core::schedule::rfc3339_utc((wright_core::events::now_ms() / 1000) as i64);
    }
    let text = format!(
        "// blueprint.kdl — {}\n// Written by Wright after you confirmed it. The UI edits this file;\n// you may edit it by hand too (`wright plan` checks your edit).\n\n{}",
        bp.meta.name,
        canon::canonical(&bp)
    );
    write_atomic(&project_dir.join("blueprint.kdl"), text.as_bytes())?;
    store.commit_blueprint(
        &canon::canonical(&bp),
        &format!("confirmed {}", bp.intent.confirmed),
    )?;
    Ok(bp)
}

/// A scripted conversation, for tests and `wright new --from`.
pub struct Scripted {
    pub answers: Vec<String>,
    pub confirm_answer: bool,
    pub transcript: Vec<String>,
}

impl InterviewIo for Scripted {
    fn say(&mut self, text: &str) {
        self.transcript.push(format!("wright: {text}"));
    }
    fn ask(&mut self) -> Option<String> {
        if self.answers.is_empty() {
            None
        } else {
            let a = self.answers.remove(0);
            self.transcript.push(format!("you: {a}"));
            Some(a)
        }
    }
    fn confirm(&mut self, lines: &[Line]) -> bool {
        for l in lines {
            self.transcript.push(format!("summary: {}", l.text));
        }
        self.confirm_answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proposals_are_checked_by_wright_not_trusted() {
        let bad = "meta { name \"x\" }\nintent { summary \"s\" confirmed \"\" }\nagent A { goal \"g\" tools \"http-read\" }\ndeliverable kind=\"k\" { check \"c\" }";
        let err = check_proposal(bad).unwrap_err();
        assert!(err.contains("not allowed to use the network"), "{err}");
        assert!(check_proposal("garbage {").unwrap_err().contains("parse"));
    }

    use wright_core::wire::json;
    use wright_runtime::models::{CompletionResponse, StopReason, Usage};

    /// A scripted model: one response per call, each a list of
    /// (tool name, JSON input) uses or text. Records every request.
    struct Scripted2 {
        turns: Vec<Vec<(&'static str, &'static str)>>,
        seen: Vec<CompletionRequest>,
    }

    impl Scripted2 {
        fn call(&mut self, req: &CompletionRequest) -> Result<CompletionResponse, String> {
            self.seen.push(req.clone());
            let turn = if self.turns.is_empty() {
                vec![("", "Done.")]
            } else {
                self.turns.remove(0)
            };
            let blocks = turn
                .into_iter()
                .enumerate()
                .map(|(i, (name, body))| {
                    if name.is_empty() {
                        Block::Text(body.into())
                    } else {
                        Block::ToolUse {
                            id: format!("t{i}"),
                            name: name.into(),
                            input: json::parse(body).unwrap(),
                        }
                    }
                })
                .collect();
            Ok(CompletionResponse {
                blocks,
                usage: Usage::default(),
                stop: StopReason::EndTurn,
                model: req.model.clone(),
            })
        }
    }

    /// A person who answers questions by picking choice 2 and confirms.
    struct Person {
        transcript: Vec<String>,
        asked: Vec<Question>,
        first: Option<String>,
    }

    impl InterviewIo for Person {
        fn say(&mut self, text: &str) {
            self.transcript.push(format!("wright: {text}"));
        }
        fn ask(&mut self) -> Option<String> {
            self.first.take()
        }
        fn confirm(&mut self, _lines: &[Line]) -> bool {
            true
        }
        fn clarify(&mut self, q: &Question) -> Option<String> {
            self.asked.push(q.clone());
            q.options.get(1).cloned()
        }
    }

    fn run(
        model: &str,
        guided: &str,
        script: Vec<Vec<(&'static str, &'static str)>>,
    ) -> (Option<Blueprint>, Person, Scripted2) {
        let dir =
            std::env::temp_dir().join(format!("wright-iv-{}-{model}-{guided}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut cfg = Config::builtin();
        cfg.interview_guided = guided.into();
        let mut person = Person {
            transcript: Vec::new(),
            asked: Vec::new(),
            first: Some("email me the top HN stories every morning".into()),
        };
        let mut m = Scripted2 {
            turns: script,
            seen: Vec::new(),
        };
        let bp = {
            let mut call = |r: &CompletionRequest, _: &mut dyn FnMut(&models::Delta)| m.call(r);
            interview_with(&dir, &cfg, &mut person, model, &mut call).unwrap()
        };
        let _ = std::fs::remove_dir_all(&dir);
        (bp, person, m)
    }

    #[test]
    fn a_small_model_that_invents_things_is_steered_to_a_valid_plan() {
        let (bp, person, m) = run(
            "qwen3-1.7b",
            "",
            vec![
                vec![(
                    "ask_person",
                    r#"{"question":"What time?","options":["7am","8am","9am"]}"#,
                )],
                vec![(
                    "set_project",
                    r#"{"name":"HN morning","summary":"Top HN stories by email each morning"}"#,
                )],
                // Two inventions in one turn: a tool and an agent.
                vec![
                    (
                        "add_agent",
                        r#"{"name":"Scraper","goal":"Get the stories","tools":["web_search"]}"#,
                    ),
                    (
                        "add_agent",
                        r#"{"name":"Mailer","goal":"Email them","tools":["http-post"],"after":["Summarizer"]}"#,
                    ),
                ],
                vec![
                    (
                        "add_agent",
                        r#"{"name":"Scraper","goal":"Get the stories","tools":["http-read"]}"#,
                    ),
                    (
                        "add_agent",
                        r#"{"name":"Mailer","goal":"Email them","tools":["http-post"],"after":["scraper"]}"#,
                    ),
                ],
                vec![(
                    "set_schedule",
                    r#"{"cron":"0 8 * * *","timezone":"Asia/Kolkata"}"#,
                )],
                vec![("finish_plan", "{}")],
                vec![
                    (
                        "set_done",
                        r#"{"check":"The email arrives by 08:05 with every story"}"#,
                    ),
                    ("finish_plan", "{}"),
                ],
                vec![("", "Here is the plan.")],
            ],
        );
        let bp = bp.expect("a confirmed plan");
        assert_eq!(person.asked.len(), 1, "the question became a card");
        assert_eq!(person.asked[0].options, vec!["7am", "8am", "9am"]);
        assert!(bp
            .agent("Mailer")
            .unwrap()
            .permissions
            .allows(wright_core::palette::Capability::Network));
        // The model saw the refusals, with the real names in them.
        let results: Vec<String> = m
            .seen
            .iter()
            .flat_map(|r| r.messages.iter())
            .flat_map(|msg| msg.blocks.iter())
            .filter_map(|b| match b {
                Block::ToolResult { content, .. } => Some(content.clone()),
                _ => None,
            })
            .collect();
        assert!(
            results
                .iter()
                .any(|c| c.contains("The person answered: 8am")),
            "{results:?}"
        );
        assert!(
            results
                .iter()
                .any(|c| c.contains("no tool 'web_search'") && c.contains("http-read")),
            "{results:?}"
        );
        assert!(
            results.iter().any(|c| c.contains("no agent 'Summarizer'")),
            "{results:?}"
        );
        assert!(
            results
                .iter()
                .any(|c| c.contains("not finished yet") && c.contains("set_done")),
            "{results:?}"
        );
        // Guided mode never offered the KDL tool.
        assert!(m.seen[0]
            .tools
            .iter()
            .all(|t| t.name != "propose_blueprint"));
        assert!(m.seen[0].tools.iter().any(|t| t.name == "ask_person"));
        let _ = person.transcript;
    }

    #[test]
    fn a_big_model_writes_the_blueprint_and_can_still_ask() {
        let kdl = r#"{"kdl":"meta { name \"x\" }\nintent { summary \"s\" confirmed \"\" }\nagent A { goal \"g\" }\ndeliverable kind=\"k\" { check \"c\" }"}"#;
        let (bp, person, m) = run(
            "claude-opus-4.6",
            "",
            vec![
                vec![(
                    "ask_person",
                    r#"{"question":"Which list?","options":["Top","New"]}"#,
                )],
                vec![("propose_blueprint", kdl)],
                vec![("", "Ready.")],
            ],
        );
        assert!(bp.is_some());
        assert_eq!(person.asked.len(), 1);
        assert!(m.seen[0]
            .tools
            .iter()
            .any(|t| t.name == "propose_blueprint"));
        assert!(m.seen[0].tools.iter().all(|t| t.name != "add_agent"));
        // "on" guides even a big model.
        let (_, _, m) = run("claude-opus-4.6", "on", vec![vec![("", "Hi")]]);
        assert!(m.seen[0].tools.iter().any(|t| t.name == "add_agent"));
    }

    #[test]
    fn typed_answers_pick_choices_by_number() {
        let q = Question {
            text: "When?".into(),
            options: vec!["Daily".into(), "Weekly".into(), "Monthly".into()],
            multiple: true,
            other: true,
        };
        assert_eq!(answer_from(&q, "2"), "Weekly");
        assert_eq!(answer_from(&q, "1, 3"), "Daily, Monthly");
        assert_eq!(answer_from(&q, "every 2 days"), "every 2 days");
        assert_eq!(answer_from(&q, "9"), "9");
    }

    #[test]
    fn the_strict_hint_carries_the_last_error_and_stays_bounded() {
        let h = strict_hint("line 3: unknown node `agnet`");
        assert!(h.contains("STRICT FORMAT") && h.contains("unknown node `agnet`"));
        assert!(strict_hint(&"x".repeat(10_000)).len() < 2_000);
    }

    #[test]
    fn an_earlier_conversation_is_picked_up_in_turns() {
        let roles = |m: &[Message]| m.iter().map(|m| m.role == Role::User).collect::<Vec<_>>();
        // Fresh: just the message.
        let m = resumed(&[], "make a digest".into());
        assert_eq!(
            (roles(&m), m[0].blocks.clone()),
            (vec![true], vec![Block::Text("make a digest".into())])
        );
        // Wright spoke first (a fallback note), you twice in a row, blanks dropped.
        let earlier = vec![
            (false, "(using the built-in model)".to_string()),
            (true, "a digest".into()),
            (false, "Of what?".into()),
            (true, "my sales folder".into()),
            (true, "  ".into()),
        ];
        let m = resumed(&earlier, "weekly".into());
        assert_eq!(roles(&m), vec![true, false, true, false, true]);
        assert_eq!(
            m[4].blocks,
            vec![Block::Text("my sales folder\n\nweekly".into())]
        );
    }

    #[test]
    fn the_reference_mentions_every_implemented_tool() {
        let p = system_prompt("m", &Config::builtin());
        // `worker` and `mcp-call` are reached through their own card lines
        // (`worker "..."`, `mcp server=...`), offered only when this machine
        // has one — never as a bare tool name.
        for t in PALETTE
            .iter()
            .filter(|t| t.implemented && !["write-output", "worker", "mcp-call"].contains(&t.name))
        {
            assert!(p.contains(t.name), "{}", t.name);
        }
        assert!(p.contains("accept \""), "acceptance sentences are taught");
        assert!(p.contains("schema="), "typed edges are taught");
    }

    #[test]
    fn workers_are_offered_only_when_this_machine_has_one() {
        let mut cfg = Config::parse("", "t").unwrap();
        for w in cfg.workers.iter_mut() {
            w.command = "/no/such/agent".into();
        }
        let none = hands_on_this_machine(&cfg);
        assert!(none.contains("Never write a `worker` line"), "{none}");
        cfg.workers[0].command = "sh".into(); // on every PATH
                                              // Installed is not enough: with no sign-in, a worker's step can
                                              // only fail ("Not logged in"), so it is not offered.
        cfg.workers[0].env = Vec::new();
        let unsigned = hands_on_this_machine(&cfg);
        assert!(
            unsigned.contains("Never write a `worker` line"),
            "an installed worker with no sign-in is not offered: {unsigned}"
        );
        cfg.workers[0].env = vec![("WORKER_TOKEN".into(), "plain-test-value".into())];
        let one = hands_on_this_machine(&cfg);
        assert!(
            one.contains(&format!("- {} (runs", cfg.workers[0].name)),
            "{one}"
        );
        assert!(
            one.contains("approval \\\"before-send\\\"")
                || one.contains("approval \"before-send\""),
            "{one}"
        );
        assert!(
            !one.contains("MCP SERVERS"),
            "no MCP section without servers"
        );
    }

    /// A real interview copied the template's promise — "total revenue =
    /// $X.XX ... top product sold = Y with Z units" — into a plan the
    /// person approved. Blanks go back to the model as problems to fix.
    #[test]
    fn placeholder_promises_are_sent_back() {
        for blank in [
            "A markdown report showing: total revenue = $X.XX, regions ranked by revenue, and top product sold = Y with Z units",
            "The total is $X",
            "Shows N items",
            "Revenue is X.XX dollars.",
        ] {
            assert!(has_placeholder(blank), "{blank}");
        }
        for real in [
            "Total revenue in report.md equals the sum of units x unit_price over every row of sales.csv.",
            "Each region's revenue is listed, sorted highest revenue first.",
            "The best-selling product by total units sold is stated and matches sales.csv.",
            "The report has an X-axis label",
            "Prices are shown as $12.50, never as cents",
        ] {
            assert!(!has_placeholder(real), "{real}");
        }
        let kdl = "meta { name \"x\" }\nintent { summary \"s\" confirmed \"\" }\nagent Reporter { goal \"g\" out \"r.md\" }\ndeliverable kind=\"file\" { check \"c\" accept \"total revenue = $X.XX\" }\n";
        let err = check_proposal(kdl).unwrap_err();
        assert!(err.contains("not checkable"), "{err}");
        assert!(check_proposal(&kdl.replace("$X.XX", "the sum over every row")).is_ok());
    }

    #[test]
    fn the_format_example_carries_no_schedule_or_channel_to_copy() {
        assert!(
            !FORMAT_REFERENCE.contains("cron=\"0 8"),
            "no concrete schedule to copy"
        );
        assert!(
            !FORMAT_REFERENCE.contains("kind=\"email\""),
            "no email delivery to copy"
        );
        assert!(
            !FORMAT_REFERENCE.contains("agent Fetcher"),
            "no stock agent name to copy"
        );
    }
}
