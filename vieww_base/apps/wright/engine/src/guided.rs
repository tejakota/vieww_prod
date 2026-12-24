//! Guided interviews: how a small model builds a plan without inventing one.
//!
//! A big model can write a whole blueprint in Wright's KDL dialect and fix it
//! from the validator's errors. A small one (the built-in Qwen3-1.7B, a
//! "mini" or "flash" model) mostly cannot: it invents tools that do not
//! exist, wires agents to files nobody writes, and loops on syntax. So for
//! those models the Interviewer never writes KDL. It builds the plan through
//! small typed steps, each checked by Wright the moment it is made:
//!
//! ```text
//!   set_project   name, one-sentence summary, language
//!   add_agent     name, goal, tools (from the real palette), tier, after
//!   change_agent / remove_agent
//!   set_schedule  cron + time zone          (optional)
//!   set_done      what must be true, promises the person reads
//!   finish_plan   Wright writes the KDL, validates, compiles
//! ```
//!
//! Every step answers with the plan so far, in a few lines, so the model is
//! always looking at the truth instead of its memory of it. A tool that does
//! not exist is refused with the real list and the closest real name; an
//! agent that does not exist is refused with the agents that do. Names are
//! normalised (`"the fetcher"` → `Fetcher`), permissions follow the tools,
//! files between agents are named by Wright, and a sending agent gets
//! `approval "before-send"` without being asked. What is left for the model
//! is the part small models are good at: words and choices.
//!
//! Every model, big or small, can also ask the person a question with
//! choices ([`ask_tool`]): the window shows it as a card to tap, which a
//! small model's half-formed question becomes far easier to answer.

use wright_core::palette::{self, Capability, Effect};
use wright_core::wire::json::Value;
use wright_runtime::models::ToolDef;

/// A question for the person, with choices to tap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    /// Up to six short choices; empty = a free answer.
    pub options: Vec<String>,
    /// More than one choice may be picked.
    pub multiple: bool,
    /// The person may write their own answer instead.
    pub other: bool,
}

/// Most choices a question card shows.
pub const MAX_OPTIONS: usize = 6;

/// The tool every Interviewer has: ask one question with choices.
pub fn ask_tool() -> ToolDef {
    ToolDef {
        name: "ask_person".into(),
        description: "Ask the person ONE short question, with 2-6 short choices they can tap. Use it whenever you need a decision from them. Returns their answer.".into(),
        schema: r#"{"type":"object","properties":{"question":{"type":"string","description":"One short question"},"options":{"type":"array","items":{"type":"string"},"description":"2-6 short choices"},"multiple":{"type":"boolean","description":"true if several choices may be picked"}},"required":["question","options"]}"#.into(),
    }
}

/// Read an `ask_person` call. Choices are trimmed, deduplicated and capped;
/// the person can always write their own answer.
pub fn parse_question(input: &Value) -> Result<Question, String> {
    let text = input
        .str_of("question")
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or("ask_person needs a question")?
        .to_string();
    let mut options: Vec<String> = Vec::new();
    if let Some(Value::Arr(items)) = input.get("options") {
        for o in items {
            let Some(s) = o.as_str().map(str::trim) else {
                continue;
            };
            if s.is_empty() || options.iter().any(|x| x.eq_ignore_ascii_case(s)) {
                continue;
            }
            options.push(s.chars().take(80).collect());
        }
    }
    options.truncate(MAX_OPTIONS);
    Ok(Question {
        text: text.chars().take(300).collect(),
        options,
        multiple: input
            .get("multiple")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        other: true,
    })
}

/// Whether an Interviewer model gets the guided steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Guidance {
    /// Decide from the model's name (the default).
    #[default]
    Auto,
    /// Always guided.
    On,
    /// Never: the model writes the blueprint itself.
    Off,
}

impl Guidance {
    pub fn parse(s: &str) -> Option<Guidance> {
        match s {
            "auto" => Some(Guidance::Auto),
            "on" => Some(Guidance::On),
            "off" => Some(Guidance::Off),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Guidance::Auto => "auto",
            Guidance::On => "on",
            Guidance::Off => "off",
        }
    }
}

/// Whether `model` should be guided. `Auto` guides the built-in model, the
/// small tiers of the big vendors, open models up to ~14B parameters by
/// their name, and model families people have reported inventing plans
/// with. A wrong guess costs little either way: guided steps work for big
/// models too, only less freely.
pub fn needs_guidance(model: &str, setting: Guidance) -> bool {
    match setting {
        Guidance::On => true,
        Guidance::Off => false,
        Guidance::Auto => looks_small(model),
    }
}

fn looks_small(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    if m == wright_runtime::local::TEXT_MODEL {
        return true;
    }
    const WORDS: &[&str] = &[
        "mini", "nano", "flash", "lite", "haiku", "small", "tiny", "minimax", "phi", "gemma",
    ];
    // Whole words of the name only, or a word followed by its version
    // ("gemma3", "phi4"): "mini" inside "gemini" is not a small model.
    let small_word = |token: &str| {
        WORDS.iter().any(|w| {
            token
                .strip_prefix(w)
                .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
        })
    };
    if m.split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .any(small_word)
    {
        return true;
    }
    // "…-7b", "qwen2.5:3b", "llama3.1-8b-instruct": a parameter count up to 14B.
    let bytes = m.as_bytes();
    for (i, &c) in bytes.iter().enumerate() {
        if c != b'b' || i == 0 {
            continue;
        }
        let after_ok = bytes.get(i + 1).is_none_or(|n| !n.is_ascii_alphanumeric());
        if !after_ok {
            continue;
        }
        let mut j = i;
        while j > 0 && (bytes[j - 1].is_ascii_digit() || bytes[j - 1] == b'.') {
            j -= 1;
        }
        let before_ok = j == 0 || !bytes[j - 1].is_ascii_alphanumeric();
        if j < i && before_ok {
            if let Ok(n) = m[j..i].parse::<f32>() {
                if n <= 14.0 {
                    return true;
                }
            }
        }
    }
    false
}

// ── the plan being built ─────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DraftAgent {
    pub name: String,
    pub goal: String,
    /// `cheap` or `quality`.
    pub tier: String,
    pub tools: Vec<String>,
    /// Agents whose results this one receives.
    pub after: Vec<String>,
}

/// A plan assembled step by step.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub name: String,
    pub summary: String,
    pub language: String,
    pub agents: Vec<DraftAgent>,
    pub schedule: Option<(String, String)>,
    pub check: String,
    pub promises: Vec<String>,
    /// Tools the model may use: the palette minus what this machine turned
    /// off, minus the ones reached through their own lines.
    pub tools: Vec<&'static str>,
}

/// The language choices `set_project` offers.
pub const LANGUAGES: &[&str] = &["python", "node", "react", "rust", "shell", "none"];

impl Draft {
    /// An empty draft whose agents may use `tools` (names from the palette).
    pub fn new(tools: Vec<&'static str>) -> Draft {
        Draft {
            language: "none".into(),
            tools,
            ..Draft::default()
        }
    }

    /// The palette tools a guided agent may be given on a machine that
    /// turned `off` some of them.
    pub fn offered_tools(off: &[String]) -> Vec<&'static str> {
        palette::PALETTE
            .iter()
            .filter(|t| t.implemented)
            .filter(|t| !["write-output", "worker", "mcp-call", "command"].contains(&t.name))
            .filter(|t| !off.iter().any(|o| o == t.name))
            .map(|t| t.name)
            .collect()
    }

    /// The step tools, with the real tool and agent names as the choices.
    pub fn step_tools(&self) -> Vec<ToolDef> {
        let tools = enum_of(&self.tools);
        let langs = enum_of(LANGUAGES);
        let mut palette_lines = String::new();
        for t in &self.tools {
            if let Some(spec) = palette::find(t) {
                palette_lines.push_str(&format!(
                    " {}: {}.",
                    spec.name,
                    spec.summary.trim_end_matches('.')
                ));
            }
        }
        vec![
            ToolDef {
                name: "set_project".into(),
                description: "Name the project and say in one sentence what it does.".into(),
                schema: format!(
                    r#"{{"type":"object","properties":{{"name":{{"type":"string"}},"summary":{{"type":"string","description":"One sentence, in the person's words"}},"language":{{"type":"string","enum":{langs}}}}},"required":["name","summary"]}}"#
                ),
            },
            ToolDef {
                name: "add_agent".into(),
                description: format!(
                    "Add one agent: a worker with one job. Give it only the tools it needs (or none: an agent can always read what earlier agents made and write its own result). Tools:{palette_lines}"
                ),
                schema: format!(
                    r#"{{"type":"object","properties":{{"name":{{"type":"string","description":"One word, e.g. Fetcher"}},"goal":{{"type":"string","description":"One sentence: what this agent does"}},"tools":{{"type":"array","items":{{"type":"string","enum":{tools}}}}},"tier":{{"type":"string","enum":["cheap","quality"]}},"after":{{"type":"array","items":{{"type":"string"}},"description":"Names of agents whose results it needs"}}}},"required":["name","goal"]}}"#
                ),
            },
            ToolDef {
                name: "change_agent".into(),
                description: "Change an agent that already exists. Only the fields you give change.".into(),
                schema: format!(
                    r#"{{"type":"object","properties":{{"name":{{"type":"string"}},"goal":{{"type":"string"}},"tools":{{"type":"array","items":{{"type":"string","enum":{tools}}}}},"tier":{{"type":"string","enum":["cheap","quality"]}},"after":{{"type":"array","items":{{"type":"string"}}}}}},"required":["name"]}}"#
                ),
            },
            ToolDef {
                name: "remove_agent".into(),
                description: "Remove an agent.".into(),
                schema: r#"{"type":"object","properties":{"name":{"type":"string"}},"required":["name"]}"#.into(),
            },
            ToolDef {
                name: "set_schedule".into(),
                description: "Run it on a schedule. cron is 5 fields: minute hour day month weekday, e.g. \"0 8 * * *\" = every day at 08:00.".into(),
                schema: r#"{"type":"object","properties":{"cron":{"type":"string"},"timezone":{"type":"string","description":"IANA name, e.g. Asia/Kolkata"}},"required":["cron"]}"#.into(),
            },
            ToolDef {
                name: "set_done".into(),
                description: "Say what must be true when it is done, and up to 3 promises the person can read and a test can check.".into(),
                schema: r#"{"type":"object","properties":{"check":{"type":"string"},"promises":{"type":"array","items":{"type":"string"}}},"required":["check"]}"#.into(),
            },
            ToolDef {
                name: "finish_plan".into(),
                description: "The plan is complete: Wright checks it and shows it to the person.".into(),
                schema: r#"{"type":"object","properties":{}}"#.into(),
            },
        ]
    }

    /// Apply one step. Ok: the plan so far (for the model). Err: what to fix.
    pub fn apply(&mut self, step: &str, input: &Value) -> Result<String, String> {
        match step {
            "set_project" => {
                let name = text(input, "name")?;
                let summary = text(input, "summary")?;
                if let Some(l) = input.str_of("language") {
                    let l = l.trim().to_ascii_lowercase();
                    if !LANGUAGES.contains(&l.as_str()) {
                        return Err(format!(
                            "There is no language '{l}'. Choose one of: {}.",
                            LANGUAGES.join(", ")
                        ));
                    }
                    self.language = l;
                }
                self.name = one_line(&name, 60);
                self.summary = one_line(&summary, 240);
            }
            "add_agent" => {
                let name = agent_name(&text(input, "name")?)?;
                if self.agent(&name).is_some() {
                    return Err(format!(
                        "There is already an agent called {name}. Use change_agent to change it, or pick another name."
                    ));
                }
                if wright_core::compiler::SystemKind::from_name(&name).is_some() {
                    return Err(format!(
                        "{name} is one of Wright's own agents and joins by itself; give your agent another name."
                    ));
                }
                let mut a = DraftAgent {
                    name,
                    goal: one_line(&text(input, "goal")?, 240),
                    tier: "cheap".into(),
                    ..DraftAgent::default()
                };
                self.fill(&mut a, input)?;
                self.agents.push(a);
            }
            "change_agent" => {
                let name = self.existing(&text(input, "name")?)?;
                let mut a = self.agent(&name).cloned().unwrap_or_default();
                if let Some(g) = input.str_of("goal").filter(|g| !g.trim().is_empty()) {
                    a.goal = one_line(g, 240);
                }
                self.fill(&mut a, input)?;
                if let Some(slot) = self.agents.iter_mut().find(|x| x.name == name) {
                    *slot = a;
                }
            }
            "remove_agent" => {
                let name = self.existing(&text(input, "name")?)?;
                self.agents.retain(|a| a.name != name);
                for a in &mut self.agents {
                    a.after.retain(|x| *x != name);
                }
            }
            "set_schedule" => {
                let cron = text(input, "cron")?;
                wright_core::schedule::Cron::parse(&cron)
                    .map_err(|e| format!("That schedule does not work: {e}. Example: \"0 8 * * *\" is every day at 08:00."))?;
                let tz = input
                    .str_of("timezone")
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .unwrap_or("UTC")
                    .to_string();
                self.schedule = Some((cron, tz));
            }
            "set_done" => {
                self.check = one_line(&text(input, "check")?, 300);
                self.promises = match input.get("promises") {
                    Some(Value::Arr(ps)) => ps
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|p| one_line(p, 200))
                        .filter(|p| !p.is_empty())
                        .take(3)
                        .collect(),
                    _ => Vec::new(),
                };
            }
            other => {
                return Err(format!(
                    "There is no step '{other}'. The steps are: set_project, add_agent, change_agent, remove_agent, set_schedule, set_done, finish_plan, ask_person."
                ))
            }
        }
        Ok(self.so_far())
    }

    /// What `finish_plan` still needs, in words; empty when ready.
    pub fn missing(&self) -> Vec<String> {
        let mut m = Vec::new();
        if self.name.is_empty() || self.summary.is_empty() {
            m.push("call set_project (a name and one sentence)".to_string());
        }
        if self.agents.is_empty() {
            m.push("add at least one agent with add_agent".to_string());
        }
        if self.check.is_empty() {
            m.push("call set_done (what must be true when it is done)".to_string());
        }
        m
    }

    /// The plan so far, a few lines the model reads after every step.
    pub fn so_far(&self) -> String {
        let mut out = String::from("OK. The plan so far:\n");
        if self.name.is_empty() {
            out.push_str("- project: (not set)\n");
        } else {
            out.push_str(&format!(
                "- project: {} — {} ({})\n",
                self.name, self.summary, self.language
            ));
        }
        if self.agents.is_empty() {
            out.push_str("- agents: none yet\n");
        }
        for a in &self.agents {
            let tools = if a.tools.is_empty() {
                "no tools".into()
            } else {
                a.tools.join(", ")
            };
            let after = if a.after.is_empty() {
                String::new()
            } else {
                format!(", after {}", a.after.join(", "))
            };
            out.push_str(&format!(
                "- agent {}: {} [{tools}; {}{after}]\n",
                a.name, a.goal, a.tier
            ));
        }
        if let Some((c, tz)) = &self.schedule {
            out.push_str(&format!("- schedule: {c} ({tz})\n"));
        }
        if !self.check.is_empty() {
            out.push_str(&format!("- done when: {}\n", self.check));
        }
        let missing = self.missing();
        if missing.is_empty() {
            out.push_str("Ready: call finish_plan, or keep changing it.");
        } else {
            out.push_str(&format!("Still to do: {}.", missing.join("; ")));
        }
        out
    }

    fn agent(&self, name: &str) -> Option<&DraftAgent> {
        self.agents.iter().find(|a| a.name == name)
    }

    /// An agent's real name from what the model wrote, or the real list.
    fn existing(&self, raw: &str) -> Result<String, String> {
        let want = agent_name(raw).unwrap_or_default();
        if let Some(a) = self
            .agents
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(&want))
        {
            return Ok(a.name.clone());
        }
        Err(if self.agents.is_empty() {
            format!("There is no agent '{raw}': the plan has no agents yet.")
        } else {
            format!(
                "There is no agent '{raw}'. The agents are: {}.",
                self.agents
                    .iter()
                    .map(|a| a.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
    }

    /// Tools, tier and `after`, from an add/change call.
    fn fill(&self, a: &mut DraftAgent, input: &Value) -> Result<(), String> {
        if let Some(Value::Arr(ts)) = input.get("tools") {
            let mut tools = Vec::new();
            for t in ts.iter().filter_map(Value::as_str) {
                let real = self.tool(t)?;
                if !tools.contains(&real) {
                    tools.push(real);
                }
            }
            a.tools = tools.into_iter().map(String::from).collect();
        }
        if let Some(t) = input.str_of("tier") {
            let t = t.trim().to_ascii_lowercase();
            if t != "cheap" && t != "quality" {
                return Err(format!(
                    "There is no tier '{t}'. Use \"cheap\" or \"quality\"."
                ));
            }
            a.tier = t;
        }
        if let Some(Value::Arr(xs)) = input.get("after") {
            let mut after = Vec::new();
            for x in xs.iter().filter_map(Value::as_str) {
                let n = self.existing(x)?;
                if n == a.name {
                    return Err(format!("{n} cannot come after itself."));
                }
                if !after.contains(&n) {
                    after.push(n);
                }
            }
            a.after = after;
        }
        Ok(())
    }

    /// The palette's name for what the model wrote, or the real list.
    fn tool(&self, raw: &str) -> Result<&'static str, String> {
        let key = |s: &str| s.to_ascii_lowercase().replace(['_', ' '], "-");
        let want = key(raw.trim());
        if let Some(t) = self.tools.iter().find(|t| key(t) == want) {
            return Ok(t);
        }
        let closest = self
            .tools
            .iter()
            .min_by_key(|t| edit_distance(&want, t))
            .copied()
            .unwrap_or("");
        let off = palette::find(&want).is_some();
        Err(format!(
            "There is no tool '{raw}'{}. The tools are: {}. Closest: {closest}. An agent with no tools can still read earlier results and write its own.",
            if off { " on this machine (it is turned off in Settings)" } else { "" },
            self.tools.join(", ")
        ))
    }

    /// The blueprint, written by Wright. Files between agents are named
    /// after the agent that writes them; permissions follow the tools; an
    /// agent that can reach the world asks first. `models` are the tier
    /// models to use (the Interviewer's own by default).
    pub fn to_kdl(&self, models: &str) -> String {
        let mut k = String::new();
        k.push_str(&format!("meta {{ name {} format 1 }}\n", q(&self.name)));
        k.push_str(&format!(
            "intent {{ summary {} confirmed \"\" }}\n",
            q(&self.summary)
        ));
        k.push_str(&format!("project {{ language {} }}\n", q(&self.language)));
        for a in &self.agents {
            k.push_str(&format!("agent {} {{\n", a.name));
            k.push_str(&format!("  goal {}\n", q(&a.goal)));
            k.push_str(&format!("  model tier={}\n", q(&a.tier)));
            for t in &a.tools {
                k.push_str(&format!("  tools {}\n", q(t)));
            }
            for up in &a.after {
                k.push_str(&format!("  in {}\n", q(&artifact(up))));
            }
            k.push_str(&format!("  out {}\n", q(&artifact(&a.name))));
            if needs_approval(&a.tools) {
                k.push_str("  approval \"before-send\"\n  retries 0\n");
            }
            let perms = permissions(&a.tools);
            if !perms.is_empty() {
                k.push_str(&format!("  permissions {perms}\n"));
            }
            k.push_str("}\n");
        }
        for a in &self.agents {
            for up in &a.after {
                k.push_str(&format!("edge from={} to={}\n", q(up), q(&a.name)));
            }
        }
        k.push_str("chips {");
        if let Some((c, tz)) = &self.schedule {
            k.push_str(&format!(" scheduling cron={} tz={}", q(c), q(tz)));
        }
        k.push_str(" logging on tests on }\n");
        k.push_str(
            "guardrails { budget per-firing=500000 daily=3000000 wall-clock 300 max-turns 40 }\n",
        );
        k.push_str("deliverable kind=\"result\" {\n");
        k.push_str(&format!("  check {}\n", q(&self.check)));
        for p in &self.promises {
            k.push_str(&format!("  accept {}\n", q(p)));
        }
        k.push_str("}\n");
        if !models.is_empty() {
            k.push_str(&format!(
                "models {{ tier cheap prefer={m} tier quality prefer={m} }}\n",
                m = q(models)
            ));
        }
        k
    }
}

/// The file an agent writes for the next one.
fn artifact(agent: &str) -> String {
    format!("{}.json", agent.to_ascii_lowercase())
}

fn needs_approval(tools: &[String]) -> bool {
    tools
        .iter()
        .filter_map(|t| palette::find(t))
        .any(|t| t.effect == Effect::World)
}

/// The `permissions` line the tools need (empty when none).
pub fn permissions(tools: &[String]) -> String {
    let mut caps: Vec<Capability> = Vec::new();
    for t in tools.iter().filter_map(|t| palette::find(t)) {
        for c in t.caps {
            if !caps.contains(c) {
                caps.push(*c);
            }
        }
    }
    let mut out = Vec::new();
    for (cap, word) in [
        (Capability::ReadFiles, "files-read"),
        (Capability::WriteFiles, "files-write"),
        (Capability::Network, "network"),
        (Capability::Shell, "shell"),
        (Capability::Spawn, "spawn"),
    ] {
        if caps.contains(&cap) {
            out.push(format!("{word}=true"));
        }
    }
    out.join(" ")
}

fn text(input: &Value, key: &str) -> Result<String, String> {
    input
        .str_of(key)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or_else(|| format!("'{key}' is missing"))
}

fn one_line(s: &str, max: usize) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}

/// `"the email sender"` → `EmailSender`: letters and digits, each word
/// capitalised, articles dropped.
pub fn agent_name(raw: &str) -> Result<String, String> {
    let all: Vec<&str> = raw
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let filler = |w: &&str| ["the", "a", "an", "agent"].contains(&w.to_ascii_lowercase().as_str());
    // Drop articles only when something else is left ("A" is a fine name).
    let keep: Vec<&str> = if all.iter().any(|w| !filler(w)) {
        all.into_iter().filter(|w| !filler(w)).collect()
    } else {
        all
    };
    let words: Vec<String> = keep
        .into_iter()
        .map(|w| {
            let mut cs = w.chars();
            match cs.next() {
                Some(f) => f.to_ascii_uppercase().to_string() + cs.as_str(),
                None => String::new(),
            }
        })
        .collect();
    let mut name: String = words.concat();
    if name.is_empty() {
        return Err(format!(
            "'{raw}' is not a usable agent name; use one word, e.g. Fetcher."
        ));
    }
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert(0, 'A');
    }
    Ok(name.chars().take(32).collect())
}

/// A KDL string literal.
pub fn q(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' | '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn enum_of(items: &[&str]) -> String {
    let quoted: Vec<String> = items.iter().map(|i| format!("\"{i}\"")).collect();
    format!("[{}]", quoted.join(","))
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != *cb))
                .min(prev[j + 1] + 1)
                .min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use wright_core::wire::json;

    fn v(s: &str) -> Value {
        json::parse(s).unwrap()
    }

    fn draft() -> Draft {
        Draft::new(Draft::offered_tools(&[]))
    }

    #[test]
    fn small_models_are_recognised_by_name() {
        for m in [
            "qwen3-1.7b",
            "gpt-5-mini",
            "gemini-2.5-flash",
            "claude-haiku-4-5",
            "qwen2.5:7b",
            "llama3.1-8b-instruct",
            "MiniMax-M2",
            "phi-4",
            "o4-mini",
            "gpt-4o-mini",
            "gemma3:4b",
            "phi4",
            "gemini-2.0-flash-lite",
        ] {
            assert!(needs_guidance(m, Guidance::Auto), "{m}");
        }
        // A small word inside another word is not one.
        for m in [
            "gemini-2.5-pro",
            "gemini-3-pro-preview",
            "dominion-70b",
            "graphite-large",
        ] {
            assert!(!needs_guidance(m, Guidance::Auto), "{m}");
        }
        for m in [
            "claude-opus-4.6",
            "gpt-5.2",
            "deepseek-v4",
            "qwen3-235b-a22b",
            "kimi-k2",
        ] {
            assert!(!needs_guidance(m, Guidance::Auto), "{m}");
        }
        assert!(needs_guidance("claude-opus-4.6", Guidance::On));
        assert!(!needs_guidance("qwen3-1.7b", Guidance::Off));
    }

    #[test]
    fn a_plan_built_in_steps_is_valid_without_the_model_writing_kdl() {
        let mut d = draft();
        d.apply("set_project", &v(r#"{"name":"HN digest","summary":"Top HN stories, summarised, emailed at 8.","language":"python"}"#)).unwrap();
        d.apply(
            "add_agent",
            &v(r#"{"name":"the fetcher","goal":"Fetch the top 30 stories","tools":["HTTP_read"]}"#),
        )
        .unwrap();
        d.apply("add_agent", &v(r#"{"name":"Summarizer","goal":"Two sentences per story","tier":"quality","after":["fetcher"]}"#)).unwrap();
        d.apply("add_agent", &v(r#"{"name":"Mailer","goal":"Email the digest","tools":["http-post"],"after":["Summarizer"]}"#)).unwrap();
        d.apply(
            "set_schedule",
            &v(r#"{"cron":"0 8 * * *","timezone":"Asia/Kolkata"}"#),
        )
        .unwrap();
        let s = d.apply("set_done", &v(r#"{"check":"The email arrives with every story","promises":["Every story has a summary"]}"#)).unwrap();
        assert!(s.contains("Ready"), "{s}");
        let kdl = d.to_kdl("qwen3-1.7b");
        let bp = crate::interview::check_proposal(&kdl).unwrap_or_else(|e| panic!("{e}\n{kdl}"));
        let mailer = bp.agent("Mailer").unwrap();
        assert_eq!(
            mailer.approval,
            wright_core::blueprint::ApprovalPolicy::BeforeSend
        );
        assert!(bp
            .agent("Fetcher")
            .unwrap()
            .permissions
            .allows(Capability::Network));
        assert_eq!(
            bp.agent("Summarizer").unwrap().inputs,
            vec!["fetcher.json".to_string()]
        );
    }

    #[test]
    fn invented_things_are_refused_with_the_real_ones() {
        let mut d = draft();
        let e = d
            .apply(
                "add_agent",
                &v(r#"{"name":"Searcher","goal":"g","tools":["web-search"]}"#),
            )
            .unwrap_err();
        assert!(
            e.contains("no tool 'web-search'") && e.contains("http-read"),
            "{e}"
        );
        d.apply("add_agent", &v(r#"{"name":"A","goal":"g"}"#))
            .unwrap();
        let e = d
            .apply(
                "add_agent",
                &v(r#"{"name":"B","goal":"g","after":["Ghost"]}"#),
            )
            .unwrap_err();
        assert!(e.contains("no agent 'Ghost'") && e.contains("A"), "{e}");
        let e = d
            .apply("set_schedule", &v(r#"{"cron":"every morning"}"#))
            .unwrap_err();
        assert!(e.contains("0 8 * * *"), "{e}");
        let e = d.apply("teleport", &v("{}")).unwrap_err();
        assert!(e.contains("add_agent"), "{e}");
        let e = d
            .apply("add_agent", &v(r#"{"name":"Reviewer","goal":"g"}"#))
            .unwrap_err();
        assert!(e.contains("Wright's own"), "{e}");
    }

    #[test]
    fn a_tool_turned_off_on_this_machine_is_not_offered() {
        let mut d = Draft::new(Draft::offered_tools(&["http-post".to_string()]));
        assert!(!d.tools.contains(&"http-post"));
        let e = d
            .apply(
                "add_agent",
                &v(r#"{"name":"M","goal":"g","tools":["http-post"]}"#),
            )
            .unwrap_err();
        assert!(e.contains("turned off"), "{e}");
        assert!(!d.step_tools()[1].schema.contains("http-post"));
    }

    #[test]
    fn questions_are_cleaned_up() {
        let q = parse_question(&v(r#"{"question":" When? ","options":["Daily","daily"," ","Weekly","a","b","c","d","e"]}"#)).unwrap();
        assert_eq!(q.text, "When?");
        assert_eq!(q.options.len(), MAX_OPTIONS);
        assert_eq!(
            &q.options[..2],
            &["Daily".to_string(), "Weekly".to_string()]
        );
        assert!(parse_question(&v(r#"{"options":[]}"#)).is_err());
    }

    #[test]
    fn names_and_strings_are_made_safe() {
        assert_eq!(agent_name("the email sender").unwrap(), "EmailSender");
        assert_eq!(agent_name("3d maker").unwrap(), "A3dMaker");
        assert!(agent_name("!!").is_err());
        assert_eq!(agent_name("A").unwrap(), "A");
        assert_eq!(q("say \"hi\"\n\\"), "\"say \\\"hi\\\" \\\\\"");
    }
}
