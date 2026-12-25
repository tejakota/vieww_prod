//! SnapSearch — find a photo by describing it, or by showing it one.
//!
//! Built entirely on `vieww` (the sibling `../vieww` crate) rather than any
//! HTML/CSS — see `README.md` for what's real, what's mocked, and the one
//! or two places this deliberately diverges from the earlier HTML prototype
//! because the real framework doesn't have an equivalent yet.

pub mod app;
pub mod cache;
pub mod concept;
pub mod embed;
pub mod library;
pub mod photo;
pub mod screens;
pub mod state;
pub mod theme;
pub mod widgets;
pub mod workers;

/// The Android entry point — `cargo apk run` looks for this symbol.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(android: vieww_platform_winit::AndroidApp) {
    // The cache lives in the app's private directory; `build_root` has no
    // `AndroidApp`, so the path is recorded here first.
    if let Some(dir) = android.internal_data_path() {
        workers::set_android_data_dir(dir);
    }
    vieww_ui_kit::sense::set_haptics(std::rc::Rc::new(
        vieww_platform_winit::mobile_services::AndroidServices::new(&android),
    ));
    // The person's photos: the permission dialog, and MediaStore behind it.
    {
        use vieww::foundation::mobile::PhotoLibrary as _;
        use vieww_platform_winit::android_photos::{AndroidPermissions, AndroidPhotoLibrary};
        let permissions = std::rc::Rc::new(AndroidPermissions::new(&android));
        let photos = std::sync::Arc::new(AndroidPhotoLibrary::new(&android));
        let reader = photos.clone();
        library::set_content_reader(std::sync::Arc::new(move |uri| {
            reader.read(uri).map_err(|e| std::io::Error::other(e.to_string()))
        }));
        let settings = permissions.clone();
        app::set_phone(state::Phone {
            permissions: Some(permissions),
            library: Some(photos),
            open_settings: Some(std::rc::Rc::new(move || {
                let _ = settings.open_settings();
            })),
            ..state::Phone::default()
        });
    }
    let (app, slot) = app::configure(vieww_platform_winit::App::new());
    // A Firebase Game Loop launch plays the per-app scenario (CI-01); the
    // sheet phase opens and closes the search sheet.
    let app = match vieww_platform_winit::farm::Farm::from_launch(&android, "snapsearch") {
        Some(farm) => {
            let slot = slot.clone();
            farm.sheet(move |open| {
                if let Some(state) = slot.borrow().as_ref() {
                    if open {
                        state.open_sheet();
                    } else {
                        state.close_sheet();
                    }
                }
            })
            .install(app)
        }
        None => app,
    };
    let result = app.run_android(android, move |driver| app::build_root(driver, &slot));
    if let Err(err) = result {
        eprintln!("SnapSearch failed to start: {err}");
    }
}
