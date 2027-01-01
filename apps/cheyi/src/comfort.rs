//! Being there while somebody lets it out.
//!
//! Somebody says "I've had an awful day" and wants to be heard. This listens,
//! says back what it heard, comforts, and asks one gentle thing at a time; it
//! does not fix, diagnose or cheer up. It runs on the phone by rule, so it is
//! kind rather than clever, and it says what it is when asked.
//!
//! **Nothing said here is kept.** A [`Talk`] lives in memory until the talk is
//! over. There is nothing here that can write or send one.

use crate::brain::{Offer, Reply, EMERGENCY, TELE_MANAS};
use crate::hand::Gesture;

/// India's women's helpline.
pub const WOMEN: &str = "181";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Feeling {
    Loss,
    Angry,
    Anxious,
    Lonely,
    Guilty,
    Tired,
    Hurt,
    Sad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum About {
    Work,
    Study,
    Home,
    Love,
    Friend,
    Money,
    Health,
}

/// One time of letting it out, from the first words to the last.
#[derive(Debug, Clone, Default)]
pub struct Talk {
    turns: usize,
    feeling: Option<Feeling>,
    about: Option<About>,
    /// They said something that frightened me, and have not said they are safe.
    worried: bool,
    /// Lines already said: a comfort said twice is not one.
    said: Vec<&'static str>,
    /// What they said, for the hand to let go of at the end.
    pub words: Vec<String>,
}

/// What a turn came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Turn {
    /// Say this, and keep listening.
    Stay(Reply),
    /// Say this; the talk is over.
    Over(Reply),
    /// Open the hand and let the words go; the talk is over.
    LetGo(Reply),
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().replace('\u{2019}', "'").split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// Whether any of `any`, words or phrases split by commas, is said in `text`.
fn says(text: &[String], any: &str) -> bool {
    any.split(',').any(|phrase| {
        let phrase: Vec<&str> = phrase.split_whitespace().collect();
        !phrase.is_empty() && text.windows(phrase.len()).any(|w| w.iter().zip(&phrase).all(|(a, b)| a == b))
    })
}

fn feeling(text: &[String]) -> Option<Feeling> {
    const HEARD: [(Feeling, &str); 8] = [
        (Feeling::Loss, "passed away,died,funeral,lost my mother,lost my father,lost my mom,lost my dad,lost my friend,lost my dog,lost my cat,lost my baby,miscarriage,miss him,miss her,miss them,grieving,grief"),
        (Feeling::Angry, "angry,furious,mad at,so mad,pissed,hate,frustrated,frustrating,irritated,annoyed,fed up,unfair,sick of,hates me,rage,betrayed,cheated on me"),
        (Feeling::Anxious, "anxious,anxiety,worried,worry,scared,afraid,nervous,panic,panicking,stressed,stress,tense,overthinking,overwhelmed,can't sleep,pressure"),
        (Feeling::Lonely, "lonely,alone,nobody,no one,left out,ignored,isolated,homesick"),
        (Feeling::Guilty, "my fault,guilty,ashamed,regret,i failed,failure,useless,worthless,not good enough,stupid of me,i messed up,messed up,disappointed in myself,hate myself"),
        (Feeling::Tired, "tired,exhausted,drained,burnt out,burned out,burnout,no energy,can't anymore,too much,can't take,can't do this"),
        (Feeling::Hurt, "hurt,hurts,insulted,humiliated,shouted at me,yelled at me,scolded me,disrespected,broke up,breakup,rejected,dumped"),
        (Feeling::Sad, "sad,cry,crying,cried,upset,depressed,low,down,empty,numb,heartbroken,miserable,awful,terrible,horrible,bad day,rough day,hard day,worst,not okay,not ok,not fine,not good,not happy,hopeless,unhappy"),
    ];
    HEARD.iter().find(|(_, any)| says(text, any)).map(|(f, _)| *f)
}

fn about(text: &[String]) -> Option<About> {
    const HEARD: [(About, &str); 7] = [
        (About::Work, "work,job,boss,manager,office,colleague,colleagues,team,client,deadline,project,fired,laid off,interview,appraisal"),
        (About::Study, "exam,exams,college,school,marks,studies,study,assignment,teacher,professor,results"),
        (About::Love, "husband,wife,boyfriend,girlfriend,partner,relationship,breakup,broke up,marriage,ex,divorce,dating"),
        (About::Home, "mom,mother,amma,dad,father,nanna,appa,parents,family,brother,sister,in laws,son,daughter,kids,home"),
        (About::Friend, "friend,friends,friendship,roommate"),
        (About::Money, "money,loan,emi,debt,rent,salary,bills,broke,savings"),
        (About::Health, "sick,ill,illness,hospital,doctor,pain,surgery,diagnosis,diagnosed,health"),
    ];
    HEARD.iter().find(|(_, any)| says(text, any)).map(|(a, _)| *a)
}

/// Whether this is somebody starting to let something out.
#[must_use]
pub fn begins(text: &str) -> bool {
    let w = words(text);
    says(&w, "vent,let it out,need to talk,want to talk,get this off my chest,get something off my chest,listen to me,comfort me,console me,hold my hand,breathe with me,help me breathe,panic attack")
        // About themselves, or about today; not "what if I'm tired" of a film.
        || (feeling(&w).is_some() && says(&w, "i,i'm,im,i've,i'd,me,my,myself,today,everything,everyone,feeling")
            && !w.first().is_some_and(|f| ["remind", "add", "buy", "call", "wish", "move", "cancel", "done", "finished", "what", "when", "who", "where", "how", "remember"].contains(&f.as_str())))
}

/// Something practical in the middle of it: the rest of cheyi's to answer.
#[must_use]
pub fn is_errand(text: &str) -> bool {
    let w = words(text);
    matches!(w.first().map(String::as_str), Some("remind" | "wish" | "cancel" | "move")) || (w.len() > 1 && matches!(w[0].as_str(), "call" | "add"))
}

const VOICE: Gesture = Gesture::Open;

impl Talk {
    /// The first of `lines` not said yet; the last again if all were.
    fn fresh(&mut self, lines: &[&'static str]) -> &'static str {
        let line = lines.iter().find(|l| !self.said.contains(l)).or(lines.last()).copied().unwrap_or("I'm listening.");
        self.said.push(line);
        line
    }

    /// They said `text`.
    pub fn hear(&mut self, text: &str) -> Turn {
        let w = words(text);
        self.words.extend(text.split_whitespace().map(str::to_owned));
        self.turns += 1;

        if crate::brain::in_danger(text) {
            self.worried = true;
            return Turn::Stay(crate::brain::stay_with_me());
        }
        if self.worried {
            return Turn::Stay(self.after_a_fright(&w));
        }
        if says(&w, "hits me,hit me,beats me,beat me,slapped me,abuses me,abused me,abusing me,molested,raped,threatened me,threatens me,forced me,not safe at home") {
            return Turn::Stay(
                Reply::new(VOICE, "That is not your fault.", "Nobody gets to do that to you, and I believe you. Are you safe right now? If not, call 112. 181 is the women's helpline, day and night.")
                    .offer(Offer::Dial(EMERGENCY.into()))
                    .offer(Offer::Dial(WOMEN.into())),
            );
        }
        // Said on their own these are asked of me; inside a story they are part
        // of the story ("nobody even said thank you").
        let brief = w.len() <= 7;
        if brief && says(&w, "let it go,let go,let it all go,throw it away,take it away") {
            return Turn::LetGo(Reply::new(VOICE, "There. It's gone.", "You don't have to carry that now. None of it was saved."));
        }
        if says(&w, "breathe with me,help me breathe,can't breathe,breathe,calm me down,panic attack") {
            return Turn::Stay(Reply::new(Gesture::Breathe, "Breathe with my hand.", "In as it opens. Out as it closes. If your chest hurts or it doesn't ease, call 112."));
        }
        if brief && says(&w, "that's all,that's it,i'm done,i'm okay now,i'm fine now,feel better,feeling better,thank you,thanks,that helped,good night,bye") {
            let body = self.fresh(&["I'm glad you told me. Go easy on yourself today.", "You did well to say it out loud. I'm here whenever you want."]);
            return Turn::Over(Reply::new(Gesture::Love, "Any time.", body));
        }
        if says(&w, "are you real,are you human,are you a person,you're just an app,you are just an app,you're a robot,you are a robot,you're a machine") {
            return Turn::Stay(Reply::new(VOICE, "I'm an app, not a person.", "I can't feel it the way a friend would, but I can listen for as long as you like. Is there someone you'd want beside you for this too?"));
        }
        if says(&w, "you don't understand,you don't get it,not helping,doesn't help,stop saying that,shut up") {
            return Turn::Stay(Reply::new(VOICE, "You're right, and I'm sorry.", "I'll just listen. Say it any way you like."));
        }
        if says(&w, "what should i do,what do i do,what can i do,help me decide,give me advice,should i") {
            return Turn::Stay(Reply::new(VOICE, "Let's not rush it.", "If a friend told you this same thing, what would you say to them?"));
        }

        let (was, was_about) = (self.feeling, self.about);
        self.feeling = feeling(&w).or(was);
        self.about = about(&w).or(was_about);
        // Few words: room for more of them, and no guessing.
        if w.len() <= 3 && feeling(&w).is_none() && about(&w).is_none() {
            let line = self.fresh(&["I'm here. Take your time.", "Mm. Go on, if you want to.", "No hurry. I'm not going anywhere.", "I'm still with you."]);
            return Turn::Stay(Reply::new(VOICE, line, ""));
        }
        let title = match self.feeling {
            Some(f) if self.feeling != was || self.turns % 2 == 1 => self.comfort(f),
            _ => self.fresh(&["I hear you.", "That's a lot.", "I'm glad you're saying it.", "Thank you for telling me.", "That makes sense."]),
        };
        let body = if self.turns >= 5 && self.turns % 4 == 1 {
            self.fresh(&["Say “let it go” when you're ready, and I'll open my hand.", "Is there somebody who could sit with you tonight?", "Have you had some water, and a bit of rest?"])
        } else {
            self.ask()
        };
        Turn::Stay(Reply::new(VOICE, title, body))
    }

    fn comfort(&mut self, feeling: Feeling) -> &'static str {
        self.fresh(match feeling {
            Feeling::Loss => &["I'm so sorry. That's a real loss.", "Missing them this much is how much they mattered.", "There's no right way to do this. However you are today is alright."],
            Feeling::Angry => &["Anyone would be angry at that.", "That wasn't fair to you.", "You're allowed to be angry. Let it out here."],
            Feeling::Anxious => &["That sounds frightening to sit with.", "Your mind is working so hard to keep you safe.", "We can take this one small piece at a time."],
            Feeling::Lonely => &["That's a heavy kind of quiet. I'm with you now.", "Feeling alone doesn't mean you're hard to love.", "I'm glad you're talking to me."],
            Feeling::Guilty => &["You're being very hard on yourself.", "One bad moment isn't the whole of you.", "You'd forgive a friend for this. You deserve that too."],
            Feeling::Tired => &["No wonder you're tired. You've been carrying a lot.", "You don't have to be strong just now.", "Resting isn't giving up."],
            Feeling::Hurt => &["Ouch. That would hurt anyone.", "You didn't deserve that.", "It hurts because it mattered to you."],
            Feeling::Sad => &["I'm sorry it's been like this.", "It's alright to cry. I'm right here.", "You don't have to be okay right now."],
        })
    }

    /// One gentle question, about what they are talking about.
    fn ask(&mut self) -> &'static str {
        let own: &[&'static str] = match self.about {
            Some(About::Work) => &["What happened at work?", "What was the hardest part of it?", "Does anyone there see how much you're doing?"],
            Some(About::Study) => &["What's weighing on you most about it?", "Whose expectations are the loudest right now?"],
            Some(About::Home) => &["What did they say?", "What do you wish they understood?"],
            Some(About::Love) => &["What happened between you two?", "What do you need from them that you're not getting?"],
            Some(About::Friend) => &["What did they do?", "What did you wish they'd done instead?"],
            Some(About::Money) => &["Money worry follows you everywhere, doesn't it? What's closest to the edge?", "Who else knows about this?"],
            Some(About::Health) => &["How long have you been carrying this?", "Who's with you through it?"],
            None if self.feeling == Some(Feeling::Loss) => &["Would you like to tell me about them?", "What do you miss most today?"],
            None => &["What happened?", "What's been the heaviest part?"],
        };
        const ANY: [&str; 4] = ["Tell me more, if you want to.", "How long has it felt like this?", "What would feel kind to you right now?", "I'm listening. Keep going."];
        let lines: Vec<&'static str> = own.iter().chain(&ANY).copied().collect();
        self.fresh(&lines)
    }

    /// The next thing said after something that frightened me. The numbers
    /// stay on screen until they say they are safe.
    fn after_a_fright(&mut self, w: &[String]) -> Reply {
        let calls = |r: Reply| r.offer(Offer::Dial(TELE_MANAS.into())).offer(Offer::Dial(EMERGENCY.into()));
        if says(w, "i'm safe,i am safe,i won't,i will not,not going to,i called,i will call,i'll call,someone is here,someone's here") {
            self.worried = false;
            return Reply::new(Gesture::Love, "Thank you for telling me.", "I'm glad you're still here. Is there someone who can be with you tonight? You can call 14416 at any hour.")
                .offer(Offer::Dial(TELE_MANAS.into()));
        }
        let (title, body) = match self.fresh(&["1", "2", "3"]) {
            "1" => ("I'm staying with you.", "Are you thinking about ending your life right now? If you are, please call 14416 or 112 and let a person help you through this minute."),
            "2" => ("You matter, and this can change.", "Is there someone near you, right now? Go and sit where they are, and put anything you could hurt yourself with out of reach."),
            _ => ("I'm still here.", "Please let a person be with you in this. The buttons below call straight away. Tell me when you're safe."),
        };
        calls(Reply::new(VOICE, title, body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stay(t: Turn) -> Reply {
        match t {
            Turn::Stay(r) => r,
            other => panic!("it ended: {other:?}"),
        }
    }

    #[test]
    fn it_knows_somebody_letting_it_out_from_somebody_with_an_errand() {
        for t in ["I had an awful day", "I'm so tired", "can I vent", "my boss shouted at me today", "I feel like a failure", "nobody listens to me", "I'm not okay"] {
            assert!(begins(t), "{t}");
        }
        for t in ["buy milk", "remind me to call the sad clown", "what do I have today", "call Amma", "sad song playlist", "remember I hate coriander", "I'm happy"] {
            assert!(!begins(t), "{t}");
        }
    }

    #[test]
    fn it_answers_what_was_said_and_does_not_repeat_itself() {
        let mut talk = Talk::default();
        let first = stay(talk.hear("my boss yelled at me in front of everyone and I'm so angry"));
        assert_eq!(first.title, "Anyone would be angry at that.");
        assert_eq!(first.body, "What happened at work?");
        let mut heard = vec![first.title, first.body];
        for t in ["he said my work was useless in front of the whole team", "I worked all weekend on that project", "and nobody even said thank him", "I just sat there and smiled"] {
            let r = stay(talk.hear(t));
            assert!(!heard.contains(&r.title) && !heard.contains(&r.body), "again: {r:?}");
            heard.extend([r.title, r.body]);
        }
    }

    #[test]
    fn a_loss_is_met_as_one() {
        let r = stay(Talk::default().hear("my grandmother passed away last week"));
        assert_eq!((r.title.as_str(), r.body.as_str()), ("I'm so sorry. That's a real loss.", "Would you like to tell me about them?"));
    }

    #[test]
    fn it_ends_when_they_end_it() {
        let mut talk = Talk::default();
        talk.hear("I'm so stressed about exams");
        stay(talk.hear("I helped all of them and nobody even said thank you to me"));
        assert!(matches!(talk.hear("let it go"), Turn::LetGo(_)));
        assert!(matches!(Talk::default().hear("thank you, that helped"), Turn::Over(_)));
    }

    #[test]
    fn danger_keeps_the_numbers_up_until_they_are_safe() {
        let mut talk = Talk::default();
        for t in ["I want to die", "yes", "I don't know", "whatever", "thanks bye", "let it go"] {
            let r = stay(talk.hear(t));
            assert!(r.offers.contains(&Offer::Dial(TELE_MANAS.into())), "{t}: {r:?}");
        }
        assert_eq!(stay(talk.hear("okay I'm safe, my sister is here")).title, "Thank you for telling me.");
        assert!(matches!(talk.hear("thank you"), Turn::Over(_)));
    }

    #[test]
    fn being_hurt_by_somebody_is_not_talked_around() {
        let r = stay(Talk::default().hear("my husband hits me"));
        assert_eq!(r.offers, [Offer::Dial(EMERGENCY.into()), Offer::Dial(WOMEN.into())]);
    }

    #[test]
    fn it_does_not_pretend_to_be_a_person() {
        assert!(stay(Talk::default().hear("are you real")).title.contains("not a person"));
    }
}
