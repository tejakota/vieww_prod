# Cheyi

A private voice assistant that is a hand. చేయి is Telugu for "hand", and for
"do it". Touch the hand and talk; it answers aloud and with a gesture. One
home screen, and settings.

```sh
cargo run                                   # a window; type, as a desktop has no recogniser here
cargo test                                  # 59 tests
cargo run --example shots -- /tmp/shots     # every state as a picture
```

The APK is built by CI: **Actions ▸ 3 · Build ▸ cheyi ▸ Android**.

## What to say

| | |
|---|---|
| To do | "remind me to call Amma at five", "gym tomorrow morning", "water the plants every day at 7" |
| The day | "what do I have today", "done with two", "move gym to Friday at 6", "cancel gym" |
| People | "Amma's birthday is 4 March", "Ravi's number is 98…", "call Ravi", "wish Ravi" |
| Remembering | "my sister lives in Pune", then "where does my sister live" |
| Letting it out | "I'm so tired of everything", and it stays with you; "breathe with me"; "let it go", or shake the phone |

## What makes it itself

* **The day is on one hand.** Raised fingers are what is left to do.
* **It comforts, and keeps nothing.** While somebody lets it out it listens,
  says back what it heard and asks one gentle thing at a time. It is kept in
  memory until the talk ends, and is never written or sent
  (`src/comfort.rs` has nothing that could). Words that suggest danger bring
  up Tele MANAS (14416) and 112, which stay until they say they are safe.
* **It says what it sent.** Settings lists every sending, to whom, and how
  many bytes.

## The hand

A rigged model of a real hand, bent at every joint and drawn live by
`src/flesh.rs`: light goes a little way into the skin, fingers shade the palm
and each other, and folds, nails and tendons are worked out from the shape. In
settings it is a woman's or a man's (two shapes, not two colours), in five skin
tones, right or left, with or without gorintaku. Tilting the phone turns it,
except while it listens: then it holds still, and a light behind it follows the
voice.

The app opens with a namaste (`src/splash.rs`): two hands meet, bow, and open
onto the home screen. It waves hi when the app is opened and bye on the way out by the back gesture
(or "bye"). Leaving by the home gesture gives an app no time to wave. Swipe the
hand up for a high five, down for a bump, across for a wave; hold it and it
holds you; shake the phone for rock, paper, scissors. It knows thirty hands of
a phone's keyboard (`hand::KEYS`), seven of them with two hands, in one scene: they touch, and
shade each other: press one in
settings, say it, or type it.

It is never drawn on the thread that shows it. While it moves, a lighter model
is drawn at one of five sizes, whichever fits in 13 ms by its own timing; a
moment after it stops, the fine one is drawn at the screen's sharpness. A slow
phone sees the hand a little less often, and everything else as smoothly as
ever. A tremor does not redraw it; turning the phone does.

The shape and its joints are the WebXR input profiles' generic hand (MIT, see
`assets/hand/LICENSE.txt`). `examples/fit.rs` found the poses where fingers
touch; `examples/speed.rs` times it.

## What is private, exactly

| What | Where it goes |
|---|---|
| Speech | Android's on-device recogniser (Android 12+). Whichever English it has is used, and one is downloaded if it has none. Where a phone has none there is a place to type, and a switch, off until the person turns it on, for the phone's usual speech service, which may send the voice to its maker. |
| Its voice | Only installed voices that need no network. |
| Todos, people, notes, API keys | One file, AES-256-GCM (`../sealed`), under a key made on the phone. Left out of Android's backup. |
| The backup, in a Qdrant cluster (off until set up; the app only calls it "Backup") | Every record sealed on the phone, padded, under a hashed id, with no vector. Qdrant sees how many blocks, their rounded sizes, and when. |
| A question to a language model (off until switched on) | **Not encrypted from the model:** a model has to read a question to answer it. Known names, capitalised words, numbers, emails and links are swapped for placeholders; the exact text is shown; it goes only if they press send. A name in small letters that cheyi has never met can get through. |

The Qdrant key is the person's own, kept sealed on their phone. Do **not** ship
one key inside the app to everybody: anybody could take it out and wipe the
collection. For many users put a server in front, as `../travelnn/worker` does.

## Opening it from anywhere (Android)

The phone's assistant (settings ▸ Make me the phone's assistant: the assistant
gesture or holding Home), a floating hand over other apps, or a quick-settings
tile. There is no "hey Cheyi": that needs the microphone on all day.

## Known gaps

* **Not yet run on a phone.** The Rust half type-checks for
  `aarch64-linux-android` and the Java half's calls were checked against
  Android's published API list, but no APK has been built or installed yet.
* **The hand's speed on a phone is not measured.** On a two-core cloud machine
  a 320-pixel frame takes 11 ms.
* **Not yet pointed at a real Qdrant.** Tested against a stand-in for the
  calls it makes; travelnn uses the same ones.
* **It comforts by rule.** Kind, not clever; it is not a therapist and says so.
* **English**, with times and dates as they are said in India.
* **The key is a file beside the vault**, not in the phone's hardware
  keystore (`../sealed` says what that means). The encryption has had no
  outside review.
* **Android only.** iOS does not let an app float over others or replace Siri.
* **Google Play** asks for a reason for the floating hand's service and for
  exact alarms.
* **The name** was only looked for on the web: check the stores and the
  trademark registry.
