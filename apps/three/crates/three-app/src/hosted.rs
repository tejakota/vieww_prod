//! 3 opened inside a bundle (`vieww_platform_winit::hosted`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use vieww::prelude::*;
use vieww_platform_winit::hosted::{Host, Hosted};

use crate::shell;
use crate::state::Ui;

/// Frames while something moves, as `shell::app_for` paces them, by a thread
/// that ends with the app.
struct Open {
    ui: Ui,
    moving: Arc<AtomicBool>,
    open: Arc<AtomicBool>,
    pacer: std::thread::Thread,
}

impl Hosted for Open {
    fn frame(&mut self, _driver: &mut FrameDriver) {
        let busy = self.ui.tick_real();
        self.moving.store(busy, Ordering::Release);
        if busy {
            self.pacer.unpark();
        }
    }

    fn back(&mut self) -> bool {
        self.ui.back()
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.open.store(false, Ordering::Release);
        self.pacer.unpark();
        self.ui.tilt.stop();
    }
}

/// The store would not open: say so, where the app would have been.
struct Failed;

impl Hosted for Failed {}

/// Open the app on `driver`, with its store in the host's folder.
pub fn open(driver: &mut FrameDriver, host: Host) -> Box<dyn Hosted> {
    let (store, me) = match shell::open(&host.dir.join("three-store")) {
        Ok(opened) => opened,
        Err(error) => {
            driver.set_root(Center::new().child(Text::new(format!("3 could not open its store: {error}"))));
            return Box::new(Failed);
        }
    };
    let ui = shell::mount(driver, store, me);
    ui.start_sample();
    if driver.quality().ambient_motion {
        ui.tilt.listen(&*vieww_platform_winit::sensors::device());
    }
    let (moving, open) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(true)));
    let pacer = {
        let (moving, open, waker) = (moving.clone(), open.clone(), host.waker);
        std::thread::spawn(move || {
            while open.load(Ordering::Acquire) {
                if moving.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(16));
                    waker.wake();
                } else {
                    std::thread::park();
                }
            }
        })
        .thread()
        .clone()
    };
    Box::new(Open { ui, moving, open, pacer })
}
