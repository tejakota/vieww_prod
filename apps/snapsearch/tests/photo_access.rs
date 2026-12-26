//! Getting from the sample pictures to the person's own photos.
//!
//! The permission dialog, the photo library and the system picker are the
//! framework's scripted stand-ins; everything on this side of them — what the
//! app asks, when, what it shows for each answer, and that real image files
//! come out of the library and into the index — is the real code.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use snapsearch::embed::local::LocalEmbedder;
use snapsearch::embed::Embedder;
use snapsearch::library::{self, Loader, Origin};
use snapsearch::state::{Access, AppState, Phone};
use vieww::foundation::mobile::{LibraryPhoto, PhotoLibrary, PickedPhoto, ScriptedPhotoPicker, PHOTOS};
use vieww::foundation::permission::{PermissionState, ScriptedPermissions};
use vieww::foundation::ServiceError;
use vieww::prelude::*;

fn png(seed: u8) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, 8, 8);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let pixels: Vec<u8> = (0..64).flat_map(|i| [seed, (i * 4) as u8, 255 - seed, 255]).collect();
        writer.write_image_data(&pixels).unwrap();
    }
    out
}

/// A photo library with `count` photos, which can gain more.
struct FakeLibrary {
    photos: Mutex<Vec<LibraryPhoto>>,
}

impl FakeLibrary {
    fn with(count: usize) -> Arc<Self> {
        let library = Arc::new(Self { photos: Mutex::new(Vec::new()) });
        for i in 0..count {
            library.add(i);
        }
        library
    }

    fn add(&self, i: usize) {
        self.photos.lock().unwrap().insert(
            0,
            LibraryPhoto {
                uri: format!("content://media/external/images/media/{i}"),
                name: format!("IMG_{i:04}.png"),
                modified_secs: 1_700_000_000 + i as u64,
                bytes: 100,
                width: 8,
                height: 8,
            },
        );
    }
}

impl PhotoLibrary for FakeLibrary {
    fn list(&self, limit: usize) -> Result<Vec<LibraryPhoto>, ServiceError> {
        Ok(self.photos.lock().unwrap().iter().take(limit).cloned().collect())
    }

    fn read(&self, uri: &str) -> Result<Vec<u8>, ServiceError> {
        let id: u8 = uri.rsplit('/').next().and_then(|n| n.parse().ok()).unwrap_or(0);
        Ok(png(id.wrapping_mul(37)))
    }

    fn save_image(&self, _: &str, _: &str, _: &str, _: &[u8]) -> Result<(), ServiceError> {
        Err(ServiceError::unsupported("fake"))
    }
}

struct App {
    _runtime: Runtime,
    state: AppState,
}

impl App {
    fn new() -> Self {
        let runtime = Runtime::new();
        let embedder: Arc<dyn Embedder> = Arc::new(LocalEmbedder::new());
        let spawner: Arc<dyn vieww::foundation::task::Spawn> = Arc::new(vieww::foundation::task::Threads);
        let loader = Loader::new(spawner.clone(), embedder.clone(), Arc::new(|_: &str| None));
        let state = AppState::new(&runtime, embedder, spawner, loader, None);
        state.fall_back_to_samples();
        Self { _runtime: runtime, state }
    }

    /// Let the workers finish and take what they produced.
    fn settle(&self) {
        // The frames after start-up: a library already allowed is listed on
        // the third, once the sample pictures are on screen.
        let mut frames = 0;
        while self.state.listing_is_due() {
            self.state.list_when_due();
            frames += 1;
        }
        assert!(frames == 0 || frames == 3, "listed after {frames} frames");
        for _ in 0..400 {
            self.state.pump_loader();
            if self.state.loading.peek() == 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the library never finished loading");
    }
}

fn install_reader(library: &Arc<FakeLibrary>) {
    let reader = library.clone();
    library::set_content_reader(Arc::new(move |uri| {
        reader.read(uri).map_err(|e| std::io::Error::other(e.to_string()))
    }));
}

fn phone(permissions: ScriptedPermissions, library: &Arc<FakeLibrary>) -> (Phone, Rc<ScriptedPermissions>) {
    install_reader(library);
    let permissions = Rc::new(permissions);
    (
        Phone {
            permissions: Some(permissions.clone()),
            library: Some(library.clone()),
            ..Phone::default()
        },
        permissions,
    )
}

#[test]
fn nothing_is_asked_at_launch_and_the_samples_say_what_they_are() {
    let app = App::new();
    let (phone, permissions) = phone(ScriptedPermissions::new(), &FakeLibrary::with(3));
    app.state.connect_phone(phone);
    assert_eq!(app.state.access.peek(), Access::Ask);
    assert_eq!(app.state.origin.peek(), Origin::Samples);
    assert_eq!(permissions.times_asked(PHOTOS), 0, "a dialog at launch is a dialog nobody asked for");
}

#[test]
fn allowing_access_replaces_the_samples_with_the_persons_photos() {
    let app = App::new();
    let samples = app.state.photos.peek().len();
    let (phone, permissions) = phone(
        ScriptedPermissions::new().will_answer(PHOTOS, PermissionState::Granted),
        &FakeLibrary::with(5),
    );
    app.state.connect_phone(phone);
    app.state.request_photos();
    assert_eq!(permissions.times_asked(PHOTOS), 1);
    assert_eq!(app.state.access.peek(), Access::Ready);
    app.settle();

    let photos = app.state.photos.peek();
    assert!(samples > 5);
    assert_eq!(photos.len(), 5, "the samples are gone and the five real photos are in");
    assert!(photos.iter().all(|p| p.caption().starts_with("IMG")), "labelled by their own names");
    assert_eq!(app.state.origin.peek(), Origin::Directory(PathBuf::from("Your photos")));
    assert_eq!(app.state.load_issues.peek(), (0, 0), "every photo decoded");
}

#[test]
fn a_library_already_allowed_loads_without_asking() {
    let app = App::new();
    let (phone, permissions) = phone(
        ScriptedPermissions::new().already(PHOTOS, PermissionState::Granted),
        &FakeLibrary::with(4),
    );
    app.state.connect_phone(phone);
    app.settle();
    assert_eq!(app.state.photos.peek().len(), 4);
    assert_eq!(permissions.times_asked(PHOTOS), 0);
}

#[test]
fn a_refusal_keeps_the_samples_and_the_offer() {
    let app = App::new();
    let samples = app.state.photos.peek().len();
    let (phone, _) = phone(
        ScriptedPermissions::new().will_answer(PHOTOS, PermissionState::Denied),
        &FakeLibrary::with(5),
    );
    app.state.connect_phone(phone);
    app.state.request_photos();
    assert_eq!(app.state.access.peek(), Access::Ask, "refused once: asking again is still possible");
    assert_eq!(app.state.photos.peek().len(), samples);
    assert!(app.state.toast.peek().is_some(), "the refusal is acknowledged");
}

#[test]
fn a_permanent_refusal_leads_to_settings_instead_of_a_dialog_that_never_shows() {
    let app = App::new();
    let (mut phone, permissions) = phone(
        ScriptedPermissions::new().already(PHOTOS, PermissionState::Blocked),
        &FakeLibrary::with(5),
    );
    let opened = Rc::new(RefCell::new(0));
    let count = opened.clone();
    phone.open_settings = Some(Rc::new(move || *count.borrow_mut() += 1));
    app.state.connect_phone(phone);
    assert_eq!(app.state.access.peek(), Access::Blocked);
    app.state.request_photos();
    assert_eq!(*opened.borrow(), 1);
    assert_eq!(permissions.times_asked(PHOTOS), 0);

    // The person turns it on in Settings and comes back: no restart needed.
    permissions.set_state(PHOTOS, PermissionState::Granted);
    app.state.advance_clock();
    assert_eq!(app.state.access.peek(), Access::Ready);
    app.settle();
    assert_eq!(app.state.photos.peek().len(), 5);
}

#[test]
fn a_photo_taken_later_joins_the_library_without_a_restart() {
    let app = App::new();
    let device = FakeLibrary::with(3);
    let (phone, _) = phone(ScriptedPermissions::new().already(PHOTOS, PermissionState::Granted), &device);
    app.state.connect_phone(phone);
    app.settle();
    assert_eq!(app.state.photos.peek().len(), 3);

    device.add(9);
    // The library is looked at again on the slow clock.
    for _ in 0..500 {
        app.state.advance_clock();
    }
    app.settle();
    let photos = app.state.photos.peek();
    assert_eq!(photos.len(), 4);
    assert_eq!(photos.iter().filter(|p| p.caption().contains("0009")).count(), 1, "added once, not once per look");
}

#[test]
fn photos_chosen_in_the_picker_are_kept_and_are_there_next_launch() {
    let dir = std::env::temp_dir().join(format!("snapsearch-imports-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let picker = Rc::new(ScriptedPhotoPicker::new());
    picker.queue(vec![
        PickedPhoto { name: "IMG_0001".into(), bytes: png(10) },
        PickedPhoto { name: "IMG_0002".into(), bytes: png(200) },
    ]);
    let app = App::new();
    app.state.connect_phone(Phone {
        picker: Some(picker),
        imports: Some(dir.clone()),
        ..Phone::default()
    });
    assert_eq!(app.state.access.peek(), Access::Add);
    assert_eq!(app.state.origin.peek(), Origin::Samples);
    app.state.request_photos();
    app.settle();
    assert_eq!(app.state.photos.peek().len(), 2);
    assert_ne!(app.state.origin.peek(), Origin::Samples);

    // A second launch: no picker trip, and the photos are still there.
    let again = App::new();
    again.state.connect_phone(Phone {
        picker: Some(Rc::new(ScriptedPhotoPicker::new())),
        imports: Some(dir.clone()),
        ..Phone::default()
    });
    again.settle();
    assert_eq!(again.state.photos.peek().len(), 2);
    assert_eq!(again.state.access.peek(), Access::Add, "more can still be added");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dismissing_the_picker_changes_nothing() {
    let app = App::new();
    let samples = app.state.photos.peek().len();
    app.state.connect_phone(Phone {
        picker: Some(Rc::new(ScriptedPhotoPicker::new())),
        imports: Some(std::env::temp_dir().join("snapsearch-never")),
        ..Phone::default()
    });
    app.state.request_photos();
    assert_eq!(app.state.photos.peek().len(), samples);
    assert_eq!(app.state.origin.peek(), Origin::Samples);
}

#[test]
fn every_state_that_shows_a_card_has_words_and_a_button() {
    use snapsearch::screens::library::access_copy;
    assert!(access_copy(Access::Ready).is_none());
    for access in [Access::Ask, Access::Blocked, Access::Add] {
        let (title, body, action) = access_copy(access).unwrap();
        assert!(!title.is_empty() && !action.is_empty());
        assert!(body.contains("phone") || body.contains("Settings"), "says where the photos stay or where to go");
    }
}

/// With a real model the sample pictures are searchable a moment after they
/// are on screen, not before: the vectors come from a worker.
#[test]
fn with_a_model_the_samples_show_first_and_are_indexed_behind_them() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Says it is a model, takes its time, counts its work.
    struct Slow(AtomicUsize);
    impl Embedder for Slow {
        fn dim(&self) -> usize {
            4
        }
        fn name(&self) -> &'static str {
            "slow"
        }
        fn is_semantic(&self) -> bool {
            true
        }
        fn min_similarity(&self) -> f32 {
            0.0
        }
        fn embed_image(&self, _: &snapsearch::photo::Image_) -> Vec<f32> {
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.0.fetch_add(1, Ordering::SeqCst);
            vec![1.0, 0.0, 0.0, 0.0]
        }
        fn embed_text(&self, _: &str) -> Vec<f32> {
            vec![1.0, 0.0, 0.0, 0.0]
        }
    }

    let runtime = vieww::element::Runtime::new();
    let embedder: Arc<dyn Embedder> = Arc::new(Slow(AtomicUsize::new(0)));
    let spawner: Arc<dyn vieww::foundation::task::Spawn> = Arc::new(vieww::foundation::task::Threads);
    let loader = Loader::new(spawner.clone(), embedder.clone(), Arc::new(|_: &str| None));
    let state = AppState::new(&runtime, embedder, spawner, loader, None);

    let started = std::time::Instant::now();
    state.fall_back_to_samples();
    assert!(started.elapsed() < std::time::Duration::from_millis(100), "the model ran before the pictures showed");
    assert_eq!(state.photos.peek().len(), 48, "the pictures are there at once");
    assert!(!state.samples_are_ready());

    for _ in 0..400 {
        state.pump_loader();
        if state.samples_are_ready() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(state.samples_are_ready(), "the vectors never arrived");
    assert_eq!(state.index.borrow().len(), 48);
}
