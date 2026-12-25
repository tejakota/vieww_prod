//! Desktop entry point — and, per `vieww_platform_winit::examples::ios`,
//! also the correct entry point for iOS: iOS calls `main` itself
//! (`UIApplicationMain` is started from inside `App::run` by winit), so
//! there is no `run_ios` the way there is a `run_android`.

use vieww_platform_winit::App;

fn main() {
    #[cfg(target_os = "ios")]
    vieww_ui_kit::sense::set_haptics(std::rc::Rc::new(
        vieww_platform_winit::mobile_services::IosServices,
    ));
    // iOS has no "read the whole library" to ask for here: the person hands
    // photos over through the system picker, and they are kept in the app's
    // own folder.
    #[cfg(target_os = "ios")]
    snapsearch::app::set_phone(snapsearch::state::Phone {
        picker: Some(std::rc::Rc::new(vieww_platform_winit::mobile_services::IosServices)),
        imports: snapsearch::app::data_dir().map(|dir| dir.join("Your photos")),
        ..snapsearch::state::Phone::default()
    });
    let (app, slot) = snapsearch::app::configure(App::new());
    let result = app.run(move |driver| snapsearch::app::build_root(driver, &slot));
    match result {
        Ok(report) => println!("{report}"),
        Err(err) => eprintln!("SnapSearch failed to start: {err}"),
    }
}
