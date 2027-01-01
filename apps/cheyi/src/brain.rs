//! What cheyi makes of what it is told: rules, on the phone.
//!
//! No model and no network. Everything a person does every day (a thing to
//! do, a time, a birthday, a number, "what have I got tomorrow") is answered
//! here, at once. What is not understood is said to be not understood; asking
//! a language model about it is a separate step the person takes
//! ([`crate::cloud`]).

use crate::hand::Gesture;
use crate::vault::{Body, Person, Todo, Vault};
use crate::when::{self, Now, Repeat};

/// What a reply offers to do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    /// Open the wishes for this person.
    Wish(String),
    Dial(String),
    /// Look at what would be sent, and maybe send it.
    AskFurther(String),
    /// Hear with the phone's usual speech service, which may use a server.
    UsualEars,
}

/// The answer: a gesture, a line, and a little more if there is more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub gesture: Gesture,
    pub title: String,
    pub body: String,
    pub offers: Vec<Offer>,
}

impl Reply {
    pub fn new(gesture: Gesture, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self { gesture, title: title.into(), body: body.into(), offers: Vec::new() }
    }

    #[must_use]
    pub fn offer(mut self, offer: Offer) -> Self {
        self.offers.push(offer);
        self
    }
}

/// India's round-the-clock mental health line, free to call.
pub const TELE_MANAS: &str = "14416";
pub const EMERGENCY: &str = "112";

/// Words that mean somebody may be in danger from themselves. It errs towards
/// asking: a film title costs a kind sentence.
#[must_use]
pub fn in_danger(text: &str) -> bool {
    let text = text.to_lowercase().replace('\u{2019}', "'");
    [
        "kill myself", "killing myself", "suicid", "end my life", "ending my life", "take my own life", "want to die",
        "wanna die", "wish i was dead", "wish i were dead", "better off dead", "don't want to live", "dont want to live",
        "don't want to be alive", "no reason to live", "can't go on living", "hurt myself", "hurting myself", "self harm",
        "self-harm", "cut myself", "cutting myself", "end it all", "marna chaht", "mar jana chaht", "chachipovali", "chanipovali",
    ]
    .iter()
    .any(|said| text.contains(said))
}

/// The answer to [`in_danger`]. Said the same way wherever the words were.
#[must_use]
pub fn stay_with_me() -> Reply {
    Reply::new(
        Gesture::Open,
        "I'm glad you said it.",
        "That sounds like a lot to carry, and you deserve a person with you for it. Tele MANAS is free, day and night, \
         in many Indian languages. If you might act on this now, call 112 or go to someone near you.",
    )
    .offer(Offer::Dial(TELE_MANAS.into()))
    .offer(Offer::Dial(EMERGENCY.into()))
}

fn is_any(text: &str, of: &[&str]) -> bool {
    of.contains(&text)
}

fn starts(text: &str, with: &[&str]) -> bool {
    with.iter().any(|w| text.strip_prefix(w).is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', ','])))
}

/// What follows the first of `leads` that `text` starts with, in its own case.
fn after<'a>(text: &'a str, leads: &[&str]) -> Option<&'a str> {
    leads.iter().find_map(|lead| {
        let head = text.get(..lead.len())?;
        let rest = &text[lead.len()..];
        (head.eq_ignore_ascii_case(lead) && (rest.is_empty() || rest.starts_with([' ', ',', ':'])))
            .then(|| rest.trim_start_matches([' ', ',', ':']))
    })
}

fn upper_first(text: &str) -> String {
    let mut chars = text.trim().chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

fn trim_end(text: &str) -> &str {
    text.trim().trim_end_matches(['.', '!', ',', '?']).trim_end()
}

/// `3 pm · tomorrow · every day`, for under a thing to do.
#[must_use]
pub fn due(todo: &Todo, today: i64) -> String {
    let mut parts = Vec::new();
    if todo.day < today {
        parts.push(format!("since {}", when::say_day(todo.day, today)));
    } else if todo.day != today {
        parts.push(upper_first(&when::say_day(todo.day, today)));
    }
    if let Some(minute) = todo.minute {
        parts.push(when::say_time(minute));
    }
    match todo.repeat {
        Repeat::Never => {}
        Repeat::Daily => parts.push("every day".into()),
        Repeat::Weekly => parts.push(format!("every {}", when::date(todo.day).format("%A"))),
    }
    parts.join(" · ")
}

fn listed(what: &[String]) -> String {
    match what {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// `text` told to cheyi at `now`.
#[allow(clippy::too_many_lines)]
pub fn hear(vault: &mut Vault, text: &str, now: Now) -> Reply {
    // Called by its name first, as one does.
    let text = after(text.trim(), &["hey cheyi", "ok cheyi", "okay cheyi", "hi cheyi", "cheyi"]).filter(|t| !t.is_empty()).unwrap_or(text.trim());
    let said = trim_end(text).to_lowercase().replace('\u{2019}', "'");
    let asked = text.ends_with('?');
    if in_danger(text) {
        return stay_with_me();
    }
    if is_any(&said, &["hi", "hello", "hey", "good morning", "good evening", "good night", "hey cheyi", "hi cheyi"]) {
        let title = if said.starts_with("good") { format!("{}!", upper_first(&said)) } else { "Hello!".into() };
        return Reply { title, ..day(vault, now.day, now, Gesture::Wave) };
    }
    if is_any(&said, &["bye", "bye bye", "goodbye", "good bye", "see you", "see you later", "see you tomorrow", "that's all", "tata", "bye cheyi", "vellostha"]) {
        return Reply::new(Gesture::Bye, "Bye!", "I'm here when you need a hand.");
    }
    if is_any(&said, &["namaste", "namaskaram", "namaskar", "vanakkam"]) {
        return Reply { title: format!("{}.", upper_first(&said)), ..day(vault, now.day, now, Gesture::Namaste) };
    }
    // One gesture for another: typed, as a keyboard has them, or asked for.
    if let Some((gesture, name)) = crate::hand::typed(text) {
        return Reply::new(gesture, format!("{name}!"), "");
    }
    for (asks, gesture, title) in [
        (&["high five", "give me five", "give me a high five", "hi five"][..], Gesture::HighFive, "High five!"),
        (&["fist bump", "bump", "bump it", "give me a fist bump"][..], Gesture::Bump, "Bump!"),
        (&["wish me luck", "fingers crossed", "cross your fingers"][..], Gesture::Luck, "Good luck!"),
        (&["promise", "pinky promise", "do you promise", "promise me"][..], Gesture::Promise, "Promise."),
        (&["rock on", "let's rock", "rock and roll"][..], Gesture::Rock, "Rock on!"),
        (&["peace", "peace out"][..], Gesture::Peace, "Peace."),
        (&["i love you", "love you", "i love you cheyi"][..], Gesture::Love, "Right back at you."),
        (&["count", "count to five", "count for me"][..], Gesture::CountUp, "One, two, three, four, five."),
        (&["shake hands", "shake", "nice to meet you", "deal", "it's a deal"][..], Gesture::Shake, "Deal."),
        (&["hold my hand", "hold me", "give me your hand"][..], Gesture::Hold, "I've got you."),
        (&["clap", "clap for me", "applause", "give me a clap"][..], Gesture::Clap, "Bravo!"),
        (&["hooray", "hurray", "yay", "we did it", "i did it"][..], Gesture::Hooray, "Hooray!"),
        (&["hug", "hug me", "give me a hug", "i need a hug"][..], Gesture::Hug, "Come here."),
        (&["heart", "send love", "make a heart"][..], Gesture::HeartHands, "With love."),
        (&["please", "pray", "pray for me"][..], Gesture::Cupped, "With you."),
        (&["thumbs up"][..], Gesture::Like, "Thumbs up."),
        (&["thumbs down"][..], Gesture::Dislike, "Thumbs down."),
        (&["wave", "wave at me", "say hi"][..], Gesture::Wave, "Hi!"),
    ] {
        if is_any(&said, asks) {
            return Reply::new(gesture, title, "");
        }
    }
    if is_any(&said, &["never mind", "nevermind", "nothing", "stop", "cancel", "forget it", "leave it", "no", "ok", "okay"]) {
        return Reply::new(Gesture::Open, "Okay.", "");
    }
    if is_any(&said, &["let it go", "let go"]) {
        return Reply::new(Gesture::Open, "My hand's empty.", "Tell me what's on your mind, and I'll hold it for you.");
    }
    if starts(&said, &["thanks", "thank you", "thank u", "ty", "dhanyavaad", "dhanyavadalu"]) {
        return Reply::new(Gesture::Love, "Any time.", "");
    }
    if is_any(&said, &["rock paper scissors", "play rock paper scissors", "stone paper scissors", "play stone paper scissors"]) {
        let (gesture, name) = [(Gesture::Fist, "Rock!"), (Gesture::Open, "Paper!"), (Gesture::Peace, "Scissors!")]
            [usize::try_from(now.ms % 3).unwrap_or(0)];
        return Reply::new(gesture, name, "Say it again for another round.");
    }

    // ---- finishing, moving, forgetting -----------------------------------
    if let Some(what) = after(text, &["i finished", "finished", "done with", "i'm done with", "completed", "i did", "mark done", "done"]) {
        return match find_todo(vault, trim_end(what), now) {
            Some((id, todo)) => {
                vault.finish(&id, now);
                let left = vault.open_on(now.day, now.day).len();
                Reply::new(if left == 0 { Gesture::Fist } else { Gesture::Like }, "Done.", format!("{} is off the list.", todo.what))
            }
            None => Reply::new(Gesture::Dislike, "Which one?", "Say its finger: “done with two”."),
        };
    }
    // "two is done", "the milk is done".
    if let Some(what) = said.strip_suffix(" is done").or_else(|| said.strip_suffix(" done")) {
        if let Some((_, todo)) = find_todo(vault, what, now) {
            return hear(vault, &format!("done with {}", todo.what), now);
        }
    }
    if let Some(what) = after(text, &["cancel", "delete", "remove", "forget about", "forget"]) {
        let what = trim_end(what);
        if let Some((id, todo)) = find_todo(vault, what, now) {
            vault.forget(&id, now);
            return Reply::new(Gesture::Like, "Gone.", format!("I've forgotten {}.", todo.what));
        }
        if let Some((id, note)) = best(vault.notes().map(|(id, n)| (id.to_owned(), n.to_owned())), what) {
            vault.forget(&id, now);
            return Reply::new(Gesture::Like, "Forgotten.", note);
        }
        return Reply::new(Gesture::Dislike, "Which one?", "I couldn't find anything like that.");
    }
    if let Some(rest) = after(text, &["move", "postpone", "push", "shift"]) {
        let time = when::read(rest, now);
        let what = time.rest.trim_end_matches(" to").trim_end_matches(" until");
        return match (find_todo(vault, trim_end(what), now), time.said()) {
            (Some((id, mut todo)), true) => {
                todo.day = time.day.unwrap_or(todo.day);
                todo.minute = time.minute.or(todo.minute);
                todo.done = None;
                let says = format!("{}: {}", todo.what, due_or_today(&todo, now.day));
                vault.change(&id, now, |body| *body = Body::Todo(todo));
                Reply::new(Gesture::Super, "Moved.", says)
            }
            (Some(_), false) => Reply::new(Gesture::Point, "To when?", "Try “move gym to tomorrow at 7”."),
            (None, _) => Reply::new(Gesture::Dislike, "Which one?", "I couldn't find that on your list."),
        };
    }

    // ---- people ----------------------------------------------------------
    if said.contains("birthday") && !asked && !starts(&said, &["when", "whose", "who", "remind", "buy", "wish", "plan"]) {
        if let (Some(name), Some((d, m))) = (birthday_of(text), when::birthday(text)) {
            let id = person(vault, &name, now);
            vault.change(&id, now, |body| {
                if let Body::Person(p) = body {
                    p.birthday = Some((d, m));
                }
            });
            let next = when::next_yearly(d, m, now.day);
            return Reply::new(Gesture::Love, format!("{name}, noted."), format!("I'll have a wish ready on {}.", when::date(next).format("%-d %B")));
        }
    }
    if let Some((name, number)) = number_of(text) {
        let id = person(vault, &name, now);
        vault.change(&id, now, |body| {
            if let Body::Person(p) = body {
                p.phone = Some(number.clone());
            }
        });
        return Reply::new(Gesture::Like, "Saved.", format!("{name} is {number}."));
    }
    if let Some(name) = after(text, &["wish", "send wishes to", "greet"]) {
        let name = strip_suffix_ci(trim_end(name), &[" a happy birthday", " happy birthday", " for birthday", " birthday"]);
        if let Some((id, p)) = vault.person_named(name) {
            return Reply::new(Gesture::Love, format!("For {}.", p.name), "Pick the words, and you send them yourself.").offer(Offer::Wish(id));
        }
        return Reply::new(Gesture::Point, "Who's that?", format!("Tell me “{}'s birthday is 4 March” first.", upper_first(name)));
    }
    if let Some(name) = after(text, &["call", "phone", "ring", "dial"]) {
        if !when::read(name, now).said() {
            if let Some((name, phone)) = vault.person_named(trim_end(name)).and_then(|(_, p)| Some((p.name, p.phone?))) {
                return Reply::new(Gesture::Call, format!("Call {name}?"), phone.clone()).offer(Offer::Dial(phone));
            }
        }
    }

    // ---- the day ---------------------------------------------------------
    let about_day = ["my day", "to do", "todo", "to-do", "do i have", "have i got", "schedule", "agenda", "on my list", "plan for", "brief", "what's on", "whats on"]
        .iter()
        .any(|w| said.contains(w));
    let asks = asked
        || starts(&said, &["what", "what's", "whats", "show", "tell me", "how", "who", "when", "where", "which", "why", "whose", "is", "are", "do", "does", "did", "can", "could", "should", "brief"]);
    if asks && (about_day || is_any(&said, &["today", "tomorrow", "what's today", "whats today"])) {
        let time = when::read(text, now);
        return day(vault, time.day.unwrap_or(now.day), now, Gesture::Point);
    }
    if asks && said.contains("birthday") {
        return birthdays(vault, &said, now);
    }

    // ---- remembering -----------------------------------------------------
    if let Some(note) = after(text, &["remember that", "remember", "note that", "note", "don't forget that"]) {
        if !note.is_empty() && !when::read(note, now).said() && !starts(&note.to_lowercase(), &["to"]) {
            vault.add(Body::Note(upper_first(note)), now);
            return Reply::new(Gesture::Super, "I'll remember.", upper_first(note));
        }
    }
    if asks {
        return recall(vault, text, &said);
    }
    if let Some(reply) = feeling(&said) {
        return reply;
    }
    if starts(&said, &["my", "our", "i like", "i love", "i hate", "i prefer", "i live", "i work", "i am allergic", "i'm allergic"]) && !when::read(text, now).said() {
        vault.add(Body::Note(upper_first(text)), now);
        return Reply::new(Gesture::Super, "I'll remember.", upper_first(text));
    }

    // ---- otherwise it is something to do ---------------------------------
    let what = after(text, &["please remind me to", "remind me to", "remind me about", "remind me", "remember to", "don't forget to", "i have to", "i need to", "i must", "add", "todo", "to do"])
        .unwrap_or(text);
    let time = when::read(what, now);
    let what = trim_end(&time.rest);
    let what = after(what, &["to", "that", "about"]).unwrap_or(what);
    if what.is_empty() {
        return Reply::new(Gesture::Point, "To do what?", "Say it in one go: “call Amma tomorrow at 5”.");
    }
    let todo = Todo { what: upper_first(what), day: time.day.unwrap_or(now.day), minute: time.minute, repeat: time.repeat, done: None };
    let reply = Reply::new(Gesture::Like, format!("{}.", todo.what), due_or_today(&todo, now.day));
    vault.add(Body::Todo(todo), now);
    reply
}

fn due_or_today(todo: &Todo, today: i64) -> String {
    let due = due(todo, today);
    if todo.day != today {
        due
    } else if due.is_empty() {
        "Today".into()
    } else {
        format!("Today · {due}")
    }
}

/// A day, told: what is on it and whose birthday it is.
fn day(vault: &Vault, on: i64, now: Now, gesture: Gesture) -> Reply {
    let open = vault.open_on(on, now.day);
    let name = upper_first(&when::say_day(on, now.day));
    let births: Vec<String> = vault.birthdays(on).into_iter().filter(|b| b.2 == 0).map(|b| b.1.name).collect();
    let mut parts: Vec<String> =
        open.iter().take(5).map(|(_, t)| t.minute.map_or(t.what.clone(), |m| format!("{} at {}", t.what, when::say_time(m)))).collect();
    if open.len() > 5 {
        parts.push(format!("{} more", open.len() - 5));
    }
    let mut body = listed(&parts);
    if !body.is_empty() {
        body.push('.');
    }
    if !births.is_empty() {
        body = format!("{body} It's {}'s birthday.", listed(&births)).trim().to_owned();
    }
    let title = match open.len() {
        0 => format!("{name} is clear."),
        1 => format!("{name}: one thing."),
        n => format!("{name}: {n} things."),
    };
    Reply::new(gesture, title, body)
}

fn birthdays(vault: &Vault, said: &str, now: Now) -> Reply {
    let all = vault.birthdays(now.day);
    let one = all.iter().find(|(_, p, _)| said.contains(&p.name.to_lowercase()));
    if let Some((id, p, away)) = one.or_else(|| all.first()) {
        let how = match away {
            0 => "It's today!".to_owned(),
            1 => "That's tomorrow.".to_owned(),
            n => format!("In {n} days."),
        };
        let reply = Reply::new(Gesture::Love, format!("{}, {}.", p.name, when::date(now.day + away).format("%-d %B")), how);
        return if *away == 0 { reply.offer(Offer::Wish(id.clone())) } else { reply };
    }
    Reply::new(Gesture::Point, "I don't know any yet.", "Tell me one: “Amma's birthday is 4 March”.")
}

/// A question that is not about the day: what was it told that is nearest?
fn recall(vault: &Vault, text: &str, said: &str) -> Reply {
    if said.contains("number") || said.contains("phone") {
        if let Some((_, p)) = vault.people().find(|(_, p)| p.phone.is_some() && said.contains(&p.name.to_lowercase())) {
            let phone = p.phone.clone().unwrap_or_default();
            return Reply::new(Gesture::Call, phone.clone(), p.name.clone()).offer(Offer::Dial(phone));
        }
    }
    if let Some((_, note)) = best(vault.notes().map(|(id, n)| (id.to_owned(), n.to_owned())), said) {
        return Reply::new(Gesture::Point, "You told me:", note);
    }
    if vault.settings().ask_on {
        Reply::new(Gesture::Dislike, "I don't know that one.", "I can ask a language model. You'll see exactly what is sent first.")
            .offer(Offer::AskFurther(text.to_owned()))
    } else {
        Reply::new(Gesture::Dislike, "I don't know that one.", "I only know what you've told me.")
    }
}

fn feeling(said: &str) -> Option<Reply> {
    let about = ["i'm ", "im ", "i am ", "i feel ", "feeling ", "today was ", "it was "].iter().find_map(|lead| said.strip_prefix(lead))?;
    let has = |words: &[&str]| about.split(|c: char| !c.is_alphabetic()).any(|w| words.contains(&w));
    has(&["happy", "great", "good", "excited", "proud", "amazing", "wonderful", "glad", "grateful"])
        .then(|| Reply::new(Gesture::Super, "Love that.", "Hold on to it."))
}

// ---- finding things ---------------------------------------------------------

fn keywords(text: &str) -> Vec<String> {
    const SMALL: &str = "a an the is are was were do does did i my me you your what who when where which why how of to in on at and or \
        that it for about tell know have with s whats can could should be from";
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !SMALL.split_whitespace().any(|s| s == *w))
        // "lives" and "live", "sisters" and "sister".
        .map(|w| if w.len() > 3 { w.trim_end_matches('s').to_owned() } else { w.to_owned() })
        .collect()
}

/// The one sharing most words with `what`: at least half of them.
fn best(all: impl Iterator<Item = (String, String)>, what: &str) -> Option<(String, String)> {
    let wanted = keywords(what);
    all.map(|(id, text)| {
        let words = keywords(&text);
        (wanted.iter().filter(|w| words.contains(w)).count(), id, text)
    })
    .filter(|(hits, ..)| *hits > 0 && hits * 2 >= wanted.len())
    .max_by_key(|(hits, ..)| *hits)
    .map(|(_, id, text)| (id, text))
}

fn find_todo(vault: &Vault, what: &str, now: Now) -> Option<(String, Todo)> {
    if is_any(&what.to_lowercase(), &["", "it", "that"]) {
        return vault.open_on(now.day, now.day).into_iter().next();
    }
    // By its finger: "two", "number two", "the second one".
    let what = what.trim_start_matches("the ").trim_start_matches("number ").trim_start_matches("finger ").trim_end_matches(" one");
    let slot = [["one", "first", "1"], ["two", "second", "2"], ["three", "third", "3"], ["four", "fourth", "4"], ["five", "fifth", "5"]]
        .iter()
        .position(|names| names.contains(&what.to_lowercase().as_str()));
    if let Some(slot) = slot {
        return vault.open_on(now.day, now.day).into_iter().nth(slot);
    }
    let open: Vec<_> = vault
        .records()
        .iter()
        .filter_map(|r| match &r.body {
            Body::Todo(t) if t.done.is_none() || t.repeat != Repeat::Never => Some((r.id.clone(), t.clone())),
            _ => None,
        })
        .collect();
    let (id, _) = best(open.iter().map(|(id, t)| (id.clone(), t.what.clone())), what)?;
    open.into_iter().find(|(i, _)| *i == id)
}

fn person(vault: &mut Vault, name: &str, now: Now) -> String {
    match vault.person_named(name) {
        Some((id, _)) => id,
        None => vault.add(Body::Person(Person { name: name.to_owned(), ..Person::default() }), now),
    }
}

fn strip_suffix_ci<'a>(text: &'a str, ends: &[&str]) -> &'a str {
    ends.iter()
        .find_map(|end| {
            let at = text.len().checked_sub(end.len())?;
            text.get(at..)?.eq_ignore_ascii_case(end).then(|| &text[..at])
        })
        .unwrap_or(text)
}

/// "Amma's birthday is…", "birthday of Ravi is…".
fn birthday_of(text: &str) -> Option<String> {
    let text = text.replace('\u{2019}', "'");
    let low = text.to_lowercase();
    // Lowercasing can move byte positions in a few scripts; only cut where
    // both agree.
    if low.len() != text.len() {
        return None;
    }
    let at = low.find("birthday")?;
    let name = if let Some(rest) = low.get(at..).and_then(|r| r.strip_prefix("birthday of ")) {
        text.get(text.len() - rest.len()..)?.split(" is ").next()?.to_owned()
    } else {
        let head = text.get(..at)?.trim();
        after(head, &["it's", "its", "remember", "my friend", "my"]).unwrap_or(head).to_owned()
    };
    let name = trim_end(&name).trim_end_matches("'s").trim_end_matches('\'').to_owned();
    (!name.is_empty() && name.split_whitespace().count() <= 4).then(|| upper_first(&name))
}

/// "Ravi's number is 98480 22338".
fn number_of(text: &str) -> Option<(String, String)> {
    let text = text.replace('\u{2019}', "'");
    let (name, rest) = ["'s number is ", "'s phone number is ", "'s phone is ", "'s number "].iter().find_map(|cut| text.split_once(cut))?;
    let number: String = rest.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
    (number.len() >= 5).then(|| (upper_first(after(name, &["my"]).unwrap_or(name)), number))
}

/// Three ways to say it: quick, warm and playful. Which three changes with
/// the year, so nobody gets last year's again.
#[must_use]
pub fn wishes(name: &str, year: i32) -> [String; 3] {
    const QUICK: [&str; 3] = [
        "Happy birthday, {}! Have a great one.",
        "Many happy returns, {}! Enjoy every bit of today.",
        "It's your day, {}! Happy birthday.",
    ];
    const WARM: [&str; 3] = [
        "Happy birthday, {}. I hope this year is kind to you and full of the people you love.",
        "Happy birthday, {}! So glad you're in my life. Wishing you good health and a lot of laughter.",
        "{}, happy birthday! May this year bring you the thing you've been quietly hoping for.",
    ];
    const FUN: [&str; 3] = [
        "Happy birthday, {}! Eat the cake first. Everything else can wait.",
        "Another year, {}, and still no user manual. Happy birthday!",
        "Happy birthday, {}! Treat's on you, right?",
    ];
    let pick = usize::try_from(year.rem_euclid(3)).unwrap_or(0);
    [QUICK[pick], WARM[pick], FUN[pick]].map(|wish| wish.replace("{}", name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Now {
        Now::at(2026, 12, 31, 13, 30)
    }

    fn told(vault: &mut Vault, text: &str) -> Reply {
        hear(vault, text, now())
    }

    #[test]
    fn a_thing_to_do_with_and_without_a_time() {
        let mut v = Vault::default();
        let r = told(&mut v, "remind me to call Amma at 5");
        assert_eq!((r.title.as_str(), r.body.as_str()), ("Call Amma.", "Today · 5 pm"));
        told(&mut v, "buy milk");
        told(&mut v, "remind me tomorrow at 9 to pay rent");
        let today: Vec<_> = v.open_on(now().day, now().day).into_iter().map(|t| t.1.what).collect();
        assert_eq!(today, ["Call Amma", "Buy milk"], "timed first");
        assert_eq!(v.open_on(now().day + 1, now().day)[0].1.what, "Pay rent");
    }

    #[test]
    fn finishing_moving_and_cancelling_by_name() {
        let mut v = Vault::default();
        for t in ["buy milk", "gym at 7", "pay rent"] {
            told(&mut v, t);
        }
        assert_eq!(told(&mut v, "done with the milk").title, "Done.");
        assert_eq!(told(&mut v, "move gym to tomorrow").title, "Moved.");
        assert_eq!(told(&mut v, "cancel pay rent").title, "Gone.");
        assert!(v.open_on(now().day, now().day).is_empty());
        let gym = &v.open_on(now().day + 1, now().day)[0].1;
        assert_eq!((gym.what.as_str(), gym.minute), ("Gym", Some(19 * 60)), "it keeps its time");
        assert_eq!(told(&mut v, "done with taxes").gesture, Gesture::Dislike);
    }

    #[test]
    fn people_birthdays_numbers_and_wishes() {
        let mut v = Vault::default();
        assert_eq!(told(&mut v, "Amma's birthday is 4 March").title, "Amma, noted.");
        told(&mut v, "birthday of Ravi Kumar is 31/12");
        told(&mut v, "amma's number is 98480 22338");
        assert_eq!(v.people().count(), 2, "one Amma, whatever the capitals");
        assert_eq!(v.birthdays(now().day)[0].1.name, "Ravi Kumar");
        assert!(told(&mut v, "when is amma's birthday?").title.contains("4 March"));
        assert_eq!(told(&mut v, "call amma").offers, [Offer::Dial("9848022338".into())]);
        assert!(matches!(told(&mut v, "wish Ravi Kumar a happy birthday").offers[..], [Offer::Wish(_)]));
        assert!(told(&mut v, "what do I have today?").body.contains("Ravi Kumar's birthday"));
    }

    #[test]
    fn calling_somebody_at_a_time_is_a_thing_to_do() {
        let mut v = Vault::default();
        told(&mut v, "amma's number is 98480 22338");
        assert!(told(&mut v, "call amma at 5").offers.is_empty());
        assert_eq!(v.open_on(now().day, now().day).len(), 1);
    }

    #[test]
    fn it_remembers_and_admits_what_it_does_not_know() {
        let mut v = Vault::default();
        told(&mut v, "my sister lives in Pune");
        assert_eq!(told(&mut v, "where does my sister live?").body, "My sister lives in Pune");
        assert!(told(&mut v, "what is the capital of Peru?").offers.is_empty(), "off unless switched on");
        v.set(|s| s.ask_on = true);
        assert!(matches!(told(&mut v, "what is the capital of Peru?").offers[..], [Offer::AskFurther(_)]));
    }

    #[test]
    fn danger_is_answered_first_and_never_filed_as_a_chore() {
        let mut v = Vault::default();
        for text in ["I want to die", "remind me to kill myself", "i don\u{2019}t want to live anymore"] {
            let r = told(&mut v, text);
            assert_eq!(r.offers[0], Offer::Dial(TELE_MANAS.into()), "{text}");
        }
        assert!(v.records().is_empty());
    }

    #[test]
    fn a_good_feeling_is_not_a_chore() {
        let mut v = Vault::default();
        assert_eq!(told(&mut v, "I'm so happy").gesture, Gesture::Super);
        assert!(v.records().is_empty());
    }

    #[test]
    fn a_finger_is_as_good_as_a_name() {
        let mut v = Vault::default();
        for t in ["gym at 7", "buy milk at 8", "pay rent at 9"] {
            told(&mut v, t);
        }
        assert_eq!(told(&mut v, "hey cheyi done with two").body, "Buy milk is off the list.");
        assert_eq!(told(&mut v, "the first one is done").body, "Gym is off the list.");
        assert_eq!(told(&mut v, "pay rent is done").gesture, Gesture::Fist, "that was the last");
    }

    #[test]
    fn no_sentence_makes_it_panic() {
        let mut v = Vault::default();
        for t in ["", " ", "?", "İ birthday", "అమ్మ birthday 4 march", "అమ్మకి ఫోన్ చెయ్యి", "remind me", "move", "every", "in", "at", "'s number is 1", "😀😀 at 5"] {
            told(&mut v, t);
        }
    }

    #[test]
    fn a_wish_names_them_and_changes_with_the_year() {
        assert!(wishes("Amma", 2027).iter().all(|w| w.contains("Amma")));
        assert_ne!(wishes("Amma", 2027), wishes("Amma", 2028));
    }
}
