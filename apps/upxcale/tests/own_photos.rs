//! The person's own photos: from the picker's button to a result in their
//! gallery.
//!
//! The permission dialog, the photo library and the system picker are
//! stand-ins; the image files are real (encoded here), and everything the app
//! does with them — listing, previewing, measuring, enlarging, saving — is
//! the shipped code.

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use upxcale::photos::{self, Library};
use upxcale::screens::landing::{landing_route, Landing};
use upxcale::state::{Access, AppState, Phone, OWN_PAGE};

use vieww_asset::{AssetBundle, DirectoryBundle};
use vieww_element::{ElementTree, NavigatorController};
use vieww_foundation::mobile::{LibraryPhoto, PhotoLibrary, PickedPhoto, ScriptedPhotoPicker, PHOTOS};
use vieww_foundation::permission::{PermissionState, ScriptedPermissions};
use vieww_foundation::task::{FrameWaker, Inline, NoWaker, Spawn};
use vieww_foundation::ServiceError;
use vieww_widget::prelude::*;

fn app() -> (ElementTree, AppState) {
    let mut tree = ElementTree::new();
    let runtime = tree.runtime().clone();
    let bundle: Rc<dyn AssetBundle> =
        Rc::new(DirectoryBundle::at(concat!(env!("CARGO_MANIFEST_DIR"), "/assets")));
    let library = Rc::new(Library::new(bundle));
    let nav = NavigatorController::new(
        &runtime,
        Route::new("bootstrap", Rc::new(|_| SizedBox::shrink().into())),
    );
    let spawner: Rc<dyn Spawn> = Rc::new(Inline);
    let waker: Arc<dyn FrameWaker> = Arc::new(NoWaker);
    let state = AppState::new(runtime, library, nav.clone(), spawner, waker);
    nav.replace(landing_route(Landing { state: state.clone() }));
    tree.set_root(Landing { state: state.clone() });
    (tree, state)
}

/// A PNG of the given size with a gradient in it.
fn png(width: u32, height: u32) -> Vec<u8> {
    let pixels: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).flat_map(move |x| [(x * 255 / width) as u8, (y * 255 / height) as u8, 120, 255]))
        .collect();
    let buffer: image::RgbaImage = image::ImageBuffer::from_raw(width, height, pixels).unwrap();
    let mut out = std::io::Cursor::new(Vec::new());
    buffer.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

type Saved = (String, String, String, Vec<u8>);

/// A photo library: `(name, reported size, real size)` per photo.
struct FakeLibrary {
    /// Each library is its own phone: its URIs must not collide with another
    /// test's, because registered photos live for the whole process.
    phone: usize,
    photos: Vec<(String, (u32, u32), (u32, u32))>,
    saved: Mutex<Vec<Saved>>,
    refuses_saves: bool,
}

fn next_phone() -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl FakeLibrary {
    fn new(photos: &[(&str, (u32, u32), (u32, u32))]) -> Arc<Self> {
        Arc::new(Self {
            phone: next_phone(),
            photos: photos.iter().map(|(n, r, s)| ((*n).to_string(), *r, *s)).collect(),
            saved: Mutex::new(Vec::new()),
            refuses_saves: false,
        })
    }
}

impl PhotoLibrary for FakeLibrary {
    fn list(&self, limit: usize) -> Result<Vec<LibraryPhoto>, ServiceError> {
        Ok(self
            .photos
            .iter()
            .take(limit)
            .enumerate()
            .map(|(i, (name, reported, _))| LibraryPhoto {
                uri: format!("content://phone-{}/images/{i}", self.phone),
                name: name.clone(),
                modified_secs: 1_700_000_000 - i as u64,
                bytes: 1000,
                width: reported.0,
                height: reported.1,
            })
            .collect())
    }

    fn read(&self, uri: &str) -> Result<Vec<u8>, ServiceError> {
        let i: usize = uri.rsplit('/').next().and_then(|n| n.parse().ok()).unwrap();
        let (_, _, (w, h)) = self.photos[i];
        Ok(png(w, h))
    }

    fn save_image(&self, album: &str, name: &str, mime: &str, bytes: &[u8]) -> Result<(), ServiceError> {
        if self.refuses_saves {
            return Err(ServiceError::unsupported("an old phone"));
        }
        self.saved.lock().unwrap().push((album.into(), name.into(), mime.into(), bytes.to_vec()));
        Ok(())
    }
}

fn phone(permissions: ScriptedPermissions, library: &Arc<FakeLibrary>) -> (Phone, Rc<ScriptedPermissions>) {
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
fn nothing_is_asked_until_the_person_asks_for_their_photos() {
    let (_tree, state) = app();
    let (phone, permissions) = phone(ScriptedPermissions::new(), &FakeLibrary::new(&[("a.png", (64, 48), (64, 48))]));
    state.connect_phone(phone);
    assert_eq!(state.access.peek(), Access::Ask);
    assert_eq!(permissions.times_asked(PHOTOS), 0);
    assert!(state.own.peek().is_empty());
}

#[test]
fn allowing_access_offers_the_photos_small_enough_to_enlarge() {
    let (_tree, state) = app();
    let library = FakeLibrary::new(&[
        ("holiday.png", (64, 48), (64, 48)),
        // A modern camera shot: 12 MP. Nothing this app could add to it.
        ("camera.png", (4000, 3000), (40, 30)),
        ("chat.png", (48, 64), (48, 64)),
    ]);
    let (phone, permissions) =
        phone(ScriptedPermissions::new().will_answer(PHOTOS, PermissionState::Granted), &library);
    state.connect_phone(phone);
    state.request_photos();
    assert_eq!(permissions.times_asked(PHOTOS), 1);
    assert!(state.poll_own());

    let own = state.own.peek();
    let titles: Vec<&str> = own.iter().map(|p| p.title).collect();
    assert_eq!(titles, ["holiday", "chat"], "newest first, and the 12 MP shot is not offered");
    assert!(own.iter().all(|p| p.is_user() && p.factor == 4));
    assert_eq!(own[1].extent, photos::Extent::Portrait, "shaped like the photo it is");
    assert!(own.iter().all(|p| state.library.source(p).is_ok()), "each has a preview to show");
    assert_eq!(state.access.peek(), Access::Ready);
}

#[test]
fn a_long_library_arrives_a_page_at_a_time() {
    let (_tree, state) = app();
    let many: Vec<(String, (u32, u32), (u32, u32))> =
        (0..OWN_PAGE + 5).map(|i| (format!("page-{i}.png"), (32, 32), (32, 32))).collect();
    let refs: Vec<(&str, (u32, u32), (u32, u32))> = many.iter().map(|(n, r, s)| (n.as_str(), *r, *s)).collect();
    let (phone, _) = phone(
        ScriptedPermissions::new().already(PHOTOS, PermissionState::Granted),
        &FakeLibrary::new(&refs),
    );
    state.connect_phone(phone);
    state.poll_own();
    assert_eq!(state.own.peek().len(), OWN_PAGE);
    assert!(state.more.peek());

    state.request_photos();
    state.poll_own();
    assert_eq!(state.own.peek().len(), OWN_PAGE + 5);
    assert!(!state.more.peek(), "and then the button goes away");
}

#[test]
fn one_of_the_persons_photos_is_enlarged_from_the_original_and_saved_to_their_gallery() {
    let (_tree, state) = app();
    let library = FakeLibrary::new(&[("grandma 1987.png", (600, 400), (600, 400))]);
    let (phone, _) = phone(ScriptedPermissions::new().already(PHOTOS, PermissionState::Granted), &library);
    state.connect_phone(phone);
    state.poll_own();
    let photo = state.own.peek()[0];
    // What the picker holds is a preview, not the photo.
    let preview = state.library.source(photo).unwrap();
    assert!(preview.width() <= 320);

    state.toggle_pick(photo.id);
    assert!(state.start_render());
    while !state.poll_render() {}

    let result = state.library.result(photo).expect("a result");
    assert_eq!((result.width(), result.height()), (2400, 1600), "4x the original, not 4x the preview");
    let before = state.library.source(photo).unwrap();
    assert_eq!((before.width(), before.height()), (600, 400), "the compare sheet gets the real before");
    assert!(state.grid.peek().iter().any(|item| item.id == photo.id && item.upscaled));

    state.open_compare(photo.id);
    assert!(state.save_current());
    state.poll_save();
    let saved = library.saved.lock().unwrap();
    let (album, name, mime, bytes) = &saved[0];
    assert_eq!((album.as_str(), name.as_str(), mime.as_str()), ("upxcale", "grandma-1987-4x.jpg", "image/jpeg"));
    let (decoded, _) = vieww_asset::decode(bytes).expect("a real JPEG");
    assert_eq!((decoded.width(), decoded.height()), (2400, 1600));
    assert!(state.toast.peek().is_some_and(|t| t.contains("your photos")), "and says where it went");
}

#[test]
fn a_photo_the_library_could_not_measure_is_turned_away_when_it_is_too_large() {
    let (_tree, state) = app();
    // Reported as 0x0 (the scanner never measured it); really 3.5 MP.
    let (phone, _) = phone(
        ScriptedPermissions::new().already(PHOTOS, PermissionState::Granted),
        &FakeLibrary::new(&[("unmeasured.png", (0, 0), (2200, 1600))]),
    );
    state.connect_phone(phone);
    state.poll_own();
    assert!(state.own.peek().is_empty());
    assert!(state.toast.peek().is_some_and(|t| t.contains("unmeasured.png") && t.contains("larger")));
}

#[test]
fn a_phone_that_cannot_take_a_gallery_save_gets_a_file_instead() {
    let dir = std::env::temp_dir().join(format!("upxcale-own-{}", std::process::id()));
    upxcale::export::set_export_dir(dir.clone());
    let (_tree, state) = app();
    let library = Arc::new(FakeLibrary {
        phone: next_phone(),
        photos: vec![("old.png".into(), (40, 40), (40, 40))],
        saved: Mutex::new(Vec::new()),
        refuses_saves: true,
    });
    let (phone, _) = phone(ScriptedPermissions::new().already(PHOTOS, PermissionState::Granted), &library);
    state.connect_phone(phone);
    state.poll_own();
    let photo = state.own.peek()[0];
    state.toggle_pick(photo.id);
    assert!(state.start_render());
    while !state.poll_render() {}
    state.open_compare(photo.id);
    assert!(state.save_current());
    state.poll_save();
    assert!(dir.join("old-4x.jpg").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn photos_from_the_system_picker_join_the_choices() {
    let (_tree, state) = app();
    let picker = Rc::new(ScriptedPhotoPicker::new());
    picker.queue(vec![
        PickedPhoto { name: "IMG_0001".into(), bytes: png(80, 60) },
        PickedPhoto { name: "IMG_0002".into(), bytes: png(2200, 1600) },
    ]);
    state.connect_phone(Phone { picker: Some(picker), ..Phone::default() });
    assert_eq!(state.access.peek(), Access::Add);
    assert_eq!(state.photos_prompt(), Some("Choose from your photos"));
    state.request_photos();
    state.poll_own();
    let own = state.own.peek();
    assert_eq!(own.len(), 1, "the 3.5 MP one is turned away, with a reason");
    assert_eq!(own[0].title, "IMG_0001");
    assert!(state.toast.peek().is_some_and(|t| t.contains("IMG_0002")));
}

#[test]
fn a_refusal_for_good_points_at_settings() {
    let (_tree, state) = app();
    let (mut phone, permissions) = phone(
        ScriptedPermissions::new().already(PHOTOS, PermissionState::Blocked),
        &FakeLibrary::new(&[("a.png", (64, 48), (64, 48))]),
    );
    let opened = Rc::new(std::cell::Cell::new(0));
    let count = opened.clone();
    phone.open_settings = Some(Rc::new(move || count.set(count.get() + 1)));
    state.connect_phone(phone);
    assert_eq!(state.photos_prompt(), Some("Turn on photo access in Settings"));
    state.request_photos();
    assert_eq!(opened.get(), 1);

    permissions.set_state(PHOTOS, PermissionState::Granted);
    state.watch_access();
    state.poll_own();
    assert_eq!(state.own.peek().len(), 1, "granted in Settings, picked up on return");
}

#[test]
fn the_factor_follows_what_a_phone_can_hold() {
    assert_eq!(photos::factor_for(640, 480), Some(4));
    assert_eq!(photos::factor_for(1024, 768), Some(4));
    assert_eq!(photos::factor_for(1600, 1200), Some(2));
    assert_eq!(photos::factor_for(1080, 2400), Some(2), "a full-HD screenshot");
    assert_eq!(photos::factor_for(4000, 3000), None);
    assert_eq!(photos::factor_for(0, 0), None);
    assert_eq!(photos::extent_for(1080, 2400), photos::Extent::Tall);
    assert_eq!(photos::extent_for(1600, 900), photos::Extent::Wide);
}
