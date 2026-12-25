//! The app's promise, end to end: hand it photos, it keeps smaller copies it
//! has checked, and puts back exactly what it was given — through the same
//! messages and the same store a phone uses, on real image files.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use vavlt_app::model::Screen;
use vavlt_app::{GiveBack, Message, Platform, VavltState};
use vavlt_engine::{Item, Source};
use vieww::element::Runtime;
use vieww::foundation::task::FrameWaker;

type Files = Arc<Mutex<HashMap<String, Vec<u8>>>>;

struct Phone {
    dir: PathBuf,
    gallery: Files,
    returned: Files,
}

struct Gallery(Files);

impl Source for Gallery {
    fn read(&self, handle: &str) -> anyhow::Result<Vec<u8>> {
        self.0.lock().unwrap().get(handle).cloned().ok_or_else(|| anyhow::anyhow!("gone"))
    }
}

impl Platform for Phone {
    fn data_dir(&self) -> PathBuf {
        self.dir.clone()
    }
    fn source(&self) -> Arc<dyn Source> {
        Arc::new(Gallery(self.gallery.clone()))
    }
    fn pick(&self, _: usize, _: Sender<Message>, _: Arc<dyn FrameWaker>) {}
    fn spawn(&self, work: Box<dyn FnOnce() + Send + 'static>) {
        work();
    }
    fn give_back(&self) -> GiveBack {
        let returned = self.returned.clone();
        Arc::new(move |name, bytes| {
            if name.contains("full") {
                return Err("the disk is full".into());
            }
            returned.lock().unwrap().insert(name.into(), bytes.to_vec());
            Ok(())
        })
    }
}

#[derive(Debug)]
struct Still;
impl FrameWaker for Still {
    fn wake(&self) {}
}

fn picture(seed: u32, format: image::ImageFormat) -> Vec<u8> {
    let picture = image::RgbImage::from_fn(200, 150, |x, y| {
        image::Rgb([(x + seed) as u8, (y * 2) as u8, ((x * y + seed) / 61 % 255) as u8])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn open(dir: &std::path::Path, gallery: &Files, returned: &Files) -> (Runtime, Rc<VavltState>) {
    let runtime = Runtime::new();
    let phone = Phone { dir: dir.to_path_buf(), gallery: gallery.clone(), returned: returned.clone() };
    let state = VavltState::new(&runtime, Rc::new(phone), Arc::new(Still));
    (runtime, state)
}

#[test]
fn photos_go_in_smaller_and_come_out_the_same() {
    let dir = std::env::temp_dir().join(format!("vavlt-promise-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let gallery: Files = Arc::default();
    let returned: Files = Arc::default();
    for i in 0..3u32 {
        gallery.lock().unwrap().insert(format!("uri-{i}"), picture(i * 40, image::ImageFormat::Jpeg));
    }
    gallery.lock().unwrap().insert("uri-3".into(), picture(9, image::ImageFormat::Png));
    let before = gallery.lock().unwrap().clone();

    let (_runtime, state) = open(&dir, &gallery, &returned);
    assert_eq!(state.holdings.peek().files, 0);
    let items = (0..4)
        .map(|i| {
            let name = format!("IMG_{i}.{}", if i == 3 { "png" } else { "jpg" });
            Item::new(format!("uri-{i}"), name, before[&format!("uri-{i}")].len() as u64)
        })
        .collect();
    let mut pump = state.pump();
    state.deliver(Message::Picked(items));
    state.start_run();
    pump();
    assert_eq!(state.screen.peek(), Screen::Outcome);
    let held = state.holdings.peek();
    assert_eq!(held.files, 4);
    assert!(held.stored < held.before);
    assert_eq!(*gallery.lock().unwrap(), before, "the originals are as they were");

    // Closed and opened again, with the originals gone.
    gallery.lock().unwrap().clear();
    let (_runtime, state) = open(&dir, &gallery, &returned);
    assert_eq!(state.holdings.peek(), held, "still there next launch");
    let mut pump = state.pump();
    state.restore_all();
    assert!(state.restoring.peek());
    pump();
    assert!(!state.restoring.peek());
    let back = returned.lock().unwrap().clone();
    assert_eq!(back.len(), 4);
    for i in 0..3 {
        assert_eq!(back[&format!("IMG_{i}.jpg")], before[&format!("uri-{i}")], "byte for byte");
    }
    let pixels = |b: &[u8]| image::load_from_memory(b).unwrap().to_rgb8();
    assert_eq!(pixels(&back["IMG_3.png"]), pixels(&before["uri-3"]), "pixel for pixel");
    assert_eq!(state.holdings.peek().files, 4, "a restore is not a removal");

    // Emptying takes two taps, and leaving the page in between forgets the first.
    state.empty_vault();
    assert_eq!(state.holdings.peek().files, 4);
    state.set_tab(vavlt_app::Tab::Activity);
    state.empty_vault();
    assert_eq!(state.holdings.peek().files, 4);
    state.empty_vault();
    assert_eq!(state.holdings.peek().files, 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_cannot_be_put_back_is_named_and_kept() {
    let dir = std::env::temp_dir().join(format!("vavlt-full-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let gallery: Files = Arc::default();
    gallery.lock().unwrap().insert("a".into(), picture(3, image::ImageFormat::Jpeg));
    let (_runtime, state) = open(&dir, &gallery, &Arc::default());
    let mut pump = state.pump();
    state.deliver(Message::Picked(vec![Item::new("a", "full.jpg", 1)]));
    state.start_run();
    pump();
    state.restore_all();
    pump();
    assert!(state.pick_error.peek().contains("full.jpg"), "{}", state.pick_error.peek());
    assert_eq!(state.holdings.peek().files, 1);
    let _ = std::fs::remove_dir_all(dir);
}
