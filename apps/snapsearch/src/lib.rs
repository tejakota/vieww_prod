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
pub mod hosted;
pub mod library;
pub mod photo;
pub mod screens;
pub mod splash;
pub mod state;
pub mod theme;
pub mod widgets;
pub mod workers;

/// Hand over what the phone offers: haptics, and the person's photos.
#[cfg(target_os = "android")]
fn android_services(android: &vieww_platform_winit::AndroidApp) {
    vieww_ui_kit::sense::set_haptics(std::rc::Rc::new(
        vieww_platform_winit::mobile_services::AndroidServices::new(android),
    ));
    // The person's photos: the permission dialog, and MediaStore behind it.
    {
        use vieww::foundation::mobile::PhotoLibrary as _;
        use vieww_platform_winit::android_photos::{AndroidPermissions, AndroidPhotoLibrary};
        let permissions = std::rc::Rc::new(AndroidPermissions::new(android));
        let photos = std::sync::Arc::new(AndroidPhotoLibrary::new(android));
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
}

/// The Android entry point — `cargo apk run` looks for this symbol.
#[cfg(all(target_os = "android", not(feature = "hosted")))]
#[no_mangle]
fn android_main(android: vieww_platform_winit::AndroidApp) {
    if let Some(dir) = android.internal_data_path() {
        workers::set_android_data_dir(dir);
    }
    android_services(&android);
    let (app, slot) = app::configure(vieww_platform_winit::App::new());
    // A Firebase Game Loop launch plays the per-app scenario (CI-01); the
    // sheet phase opens and closes the search sheet.
    let farm = vieww_platform_winit::farm::Farm::from_launch(&android, "snapsearch");
    // A farm run measures the app; the splash would be in its first frames.
    let measured = farm.is_some();
    let app = match farm {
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
        // Not a farm run: let the framework measure this phone and choose
        // the CPU or the GPU rasteriser (`App::auto_rasterizer`). Nothing
        // asked for the GPU before, so every phone drew on the CPU; on a
        // Galaxy A06 that was 15 frames a second where the GPU path held 40
        // (soma at rest, 2026-12-26). A farm run keeps the path its scenario
        // names.
        None => app.auto_rasterizer(),
    };
    let result = app.run_android(android, move |driver| {
        if measured {
            app::build_root(driver, &slot);
        } else {
            app::launch(driver, &slot);
        }
    });
    if let Err(err) = result {
        eprintln!("SnapSearch failed to start: {err}");
    }
}
