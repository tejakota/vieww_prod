//! Android's on-screen keyboard, asked for the way Android will answer.
//!
//! `winit` asks once, on its own thread, naming the window's decor view, with
//! `SHOW_IMPLICIT`. An input method only opens for the view it is *serving*,
//! which is the one with the window's focus. In a `NativeActivity` that is
//! its content view on some versions of Android and the decor view on others,
//! and a request naming the wrong one is dropped with a line in the log
//! ("Ignoring showSoftInput() as view … is not served"). What the person sees
//! is a field with a caret in it and no keyboard.
//!
//! So: on the UI thread, where the input method manager expects to be called;
//! the view that has focus first and the others after; explicitly, because an
//! implicit request may be declined; until one of them is accepted.

use std::sync::{Mutex, PoisonError};

use winit::platform::android::activity::AndroidApp;

/// The activity that is running. A phone has one, and a new one replaces it.
static RUNNING: Mutex<Option<AndroidApp>> = Mutex::new(None);

pub(crate) fn remember(android: &AndroidApp) {
    *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = Some(android.clone());
}

/// Bring the keyboard up for whatever has focus.
pub(crate) fn show() {
    let running = RUNNING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let Some(android) = running else { return };
    let on_ui = android.clone();
    android.run_on_java_main_thread(Box::new(move || match ask(&on_ui) {
        Ok(Some(view)) => log::info!("soft keyboard: accepted for the {view}"),
        Ok(None) => log::warn!("soft keyboard: Android accepted the request for no view"),
        Err(error) => log::warn!("soft keyboard: {error}"),
    }));
}

fn ask(android: &AndroidApp) -> Result<Option<&'static str>, jni::errors::Error> {
    use jni::objects::{JObject, JValue};
    use jni::{jni_sig, jni_str};

    // Both pointers belong to the activity that is running now, and neither is
    // kept past this call.
    let vm = unsafe { jni::JavaVM::from_raw(android.vm_as_ptr().cast()) };
    let activity_ptr = android.activity_as_ptr();
    vm.attach_current_thread(|env| -> Result<Option<&'static str>, jni::errors::Error> {
        let activity = unsafe { JObject::from_raw(env, activity_ptr.cast()) };
        let name = env.new_string("input_method")?;
        let manager = env
            .call_method(
                &activity,
                jni_str!("getSystemService"),
                jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                &[JValue::Object(&name)],
            )?
            .l()?;
        let window = env
            .call_method(
                &activity,
                jni_str!("getWindow"),
                jni_sig!("()Landroid/view/Window;"),
                &[],
            )?
            .l()?;
        if manager.is_null() || window.is_null() {
            return Ok(None);
        }
        let decor = env
            .call_method(
                &window,
                jni_str!("getDecorView"),
                jni_sig!("()Landroid/view/View;"),
                &[],
            )?
            .l()?;
        // `android.R.id.content`, whose one child is the activity's own view.
        let content = env
            .call_method(
                &activity,
                jni_str!("findViewById"),
                jni_sig!("(I)Landroid/view/View;"),
                &[JValue::Int(0x0102_0002)],
            )?
            .l()?;
        let own = if content.is_null() {
            JObject::null()
        } else {
            env.call_method(
                &content,
                jni_str!("getChildAt"),
                jni_sig!("(I)Landroid/view/View;"),
                &[JValue::Int(0)],
            )?
            .l()?
        };
        let focused = |env: &mut jni::Env<'_>| -> Result<bool, jni::errors::Error> {
            let view = env
                .call_method(
                    &activity,
                    jni_str!("getCurrentFocus"),
                    jni_sig!("()Landroid/view/View;"),
                    &[],
                )?
                .l()?;
            if view.is_null() {
                return Ok(false);
            }
            env.call_method(
                &manager,
                jni_str!("showSoftInput"),
                jni_sig!("(Landroid/view/View;I)Z"),
                &[JValue::Object(&view), JValue::Int(0)],
            )?
            .z()
        };
        if focused(env)? {
            return Ok(Some("focused view"));
        }
        for (view, called) in [(&own, "content view"), (&decor, "window")] {
            if view.is_null() {
                continue;
            }
            // Able to hold focus from a touch, and holding it: then it is the
            // one an input method serves.
            env.call_method(
                view,
                jni_str!("setFocusableInTouchMode"),
                jni_sig!("(Z)V"),
                &[JValue::Bool(true)],
            )?;
            env.call_method(view, jni_str!("requestFocus"), jni_sig!("()Z"), &[])?;
            let shown = env
                .call_method(
                    &manager,
                    jni_str!("showSoftInput"),
                    jni_sig!("(Landroid/view/View;I)Z"),
                    &[JValue::Object(view), JValue::Int(0)],
                )?
                .z()?;
            if shown {
                return Ok(Some(called));
            }
        }
        Ok(None)
    })
}
