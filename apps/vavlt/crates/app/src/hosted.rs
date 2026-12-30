//! vavlt opened inside a bundle: everything but the platform, which the
//! Android and iOS crates supply.

use std::rc::Rc;
use std::sync::Arc;

use vieww::foundation::task::FrameWaker;
use vieww::prelude::*;
use vieww::render::hosted::Hosted;

use crate::{model::Screen, Platform, Pump, Scrolls, VavltApp, VavltState};

struct Open {
    state: Rc<VavltState>,
    _scrolls: Rc<Scrolls>,
    hook: Box<dyn FnMut()>,
}

impl Hosted for Open {
    fn frame(&mut self, _driver: &mut FrameDriver) {
        (self.hook)();
    }

    fn back(&mut self) -> bool {
        self.state.system_back()
    }

    fn sheet(&mut self, open: bool) {
        if open {
            self.state.go(Screen::Plan);
        } else {
            self.state.back();
        }
    }

    fn visit(&mut self, step: usize) -> Option<&'static str> {
        use crate::model::Tab;
        Some(match step {
            0 => {
                self.state.set_tab(Tab::Activity);
                "activity"
            }
            1 => {
                self.state.set_tab(Tab::Settings);
                "settings"
            }
            2 => {
                self.state.set_tab(Tab::Vavlt);
                "vavlt"
            }
            3 => {
                self.state.go(Screen::Plan);
                "plan"
            }
            4 => {
                self.state.back();
                "back"
            }
            _ => return None,
        })
    }
}

/// Open the app on `driver`. No splash: the person has just come from a
/// screen that says which app this is.
pub fn open(driver: &mut FrameDriver, platform: Rc<dyn Platform>, waker: Arc<dyn FrameWaker>) -> Box<dyn Hosted> {
    let runtime = driver.elements().runtime().clone();
    if let Err(error) = std::fs::create_dir_all(platform.data_dir()) {
        log::error!("could not create vavlt's folder: {error}");
    }
    let state = VavltState::new(&runtime, platform, waker);
    let pump = Pump::new();
    pump.install(&state);
    let scrolls = Rc::new(Scrolls::new(&runtime));
    scrolls.attach(driver.tickers());
    driver.set_root(VavltApp::new(state.clone(), scrolls.clone()));
    Box::new(Open { state, _scrolls: scrolls, hook: Box::new(pump.hook()) })
}
