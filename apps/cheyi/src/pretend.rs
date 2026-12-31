//! A phone that is not there: it hears what it is told to have heard and
//! writes down what it was asked. For tests and pictures.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use crate::phone::Phone;

#[derive(Debug, Default)]
pub struct Pretend {
    /// What will be heard, one answer to `heard` at a time.
    pub ears: RefCell<VecDeque<String>>,
    /// Everything said aloud.
    pub aloud: RefCell<Vec<String>>,
    /// Everything else asked for: `what with`.
    pub asked: RefCell<Vec<String>>,
    /// How many more times it is still speaking.
    speaking: Cell<u32>,
    /// How long each thing takes to say.
    pub slow: Cell<u32>,
    /// Without a voice it can neither hear nor speak.
    pub mute: bool,
    /// It can hear only with a service that is not on the phone.
    pub outside: bool,
}

impl Pretend {
    #[must_use]
    pub fn new() -> Rc<Self> {
        Rc::default()
    }

    /// One that can neither hear nor speak.
    #[must_use]
    pub fn mute() -> Rc<Self> {
        Rc::new(Self { mute: true, ..Self::default() })
    }

    /// One that has no recogniser of its own.
    #[must_use]
    pub fn outside() -> Rc<Self> {
        Rc::new(Self { outside: true, ..Self::default() })
    }

    /// The next thing it will hear, with some of it part way.
    pub fn will_hear(&self, words: &str) {
        let half: String = words.chars().take(words.chars().count() / 2).collect();
        self.ears.borrow_mut().extend([format!("wait|3|{half}"), format!("wait|8|{words}"), format!("done|0|{words}")]);
    }
}

impl Phone for Rc<Pretend> {
    fn ask(&self, what: &str, with: &str) -> Option<String> {
        if !matches!(what, "heard" | "saying" | "say" | "remind") {
            self.asked.borrow_mut().push(format!("{what} {with}").trim().to_owned());
        }
        if self.mute && matches!(what, "voice" | "listen" | "say") {
            return Some("no".into());
        }
        Some(match what {
            "voice" if self.outside => if with == "usual" { "yes outside" } else { "no outside" }.into(),
            "voice" => "yes".into(),
            "heard" => self.ears.borrow_mut().pop_front().unwrap_or_else(|| "done|0|".into()),
            "say" => {
                self.aloud.borrow_mut().push(with.to_owned());
                self.speaking.set(3 + self.slow.get());
                "ok".into()
            }
            "saying" => {
                let left = self.speaking.get();
                self.speaking.set(left.saturating_sub(1));
                if left > 0 { "yes" } else { "no" }.into()
            }
            _ => "ok".into(),
        })
    }
}
