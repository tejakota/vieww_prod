//! What cheyi asks of the phone it is on.
//!
//! One question with one string answer, whatever is being asked: the other
//! side is `java/dev/vieww/cheyi/Bridge.java`, and one method is one thing to
//! get right. Off Android nothing answers, and every caller copes with that.

use serde_json::json;

/// The phone, or whatever stands in for it.
pub trait Phone {
    /// Ask for `what`; `None` where there is nobody to ask.
    fn ask(&self, what: &str, with: &str) -> Option<String>;
}

/// No phone: a desktop, a test, a picture.
#[derive(Debug, Clone, Copy)]
pub struct NoPhone;

impl Phone for NoPhone {
    fn ask(&self, _: &str, _: &str) -> Option<String> {
        None
    }
}

/// A notification to come. `title` is empty where the lock screen should not
/// say what it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alarm {
    pub id: i32,
    /// Milliseconds since the epoch.
    pub at: i64,
    pub title: String,
}

#[must_use]
pub fn alarms_json(alarms: &[Alarm]) -> String {
    json!(alarms.iter().map(|a| json!({ "id": a.id, "at": a.at, "title": a.title })).collect::<Vec<_>>()).to_string()
}

#[cfg(target_os = "android")]
pub use android::Android;

#[cfg(target_os = "android")]
mod android {
    use jni::objects::{Global, JClass, JObject, JString, JValue};
    use jni::{jni_sig, jni_str, Env, JavaVM};

    use super::Phone;

    /// The bridge class, found through the activity's own class loader: a
    /// native thread's `FindClass` only knows the system's classes.
    pub struct Android {
        vm: JavaVM,
        activity: Global<JObject<'static>>,
        bridge: Global<JClass<'static>>,
    }

    impl std::fmt::Debug for Android {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Android")
        }
    }

    impl Android {
        /// `None` if the APK was built without its Java half: the app then
        /// runs as it does on a desktop.
        #[must_use]
        pub fn new(app: &vieww_platform_winit::AndroidApp) -> Option<Self> {
            // SAFETY: the VM and activity pointers are the ones the activity
            // handed this process, alive for as long as it is.
            let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
            let raw = app.activity_as_ptr();
            let found = vm.attach_current_thread(|env: &mut Env| -> Result<_, jni::errors::Error> {
                // SAFETY: as above; the local wrapper does not outlive the call.
                let activity = unsafe { JObject::from_raw(env, raw.cast()) };
                let loader = env
                    .call_method(&activity, jni_str!("getClassLoader"), jni_sig!("()Ljava/lang/ClassLoader;"), &[])?
                    .l()?;
                let name = env.new_string("dev.vieww.cheyi.Bridge")?;
                let class = env
                    .call_method(&loader, jni_str!("loadClass"), jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"), &[JValue::Object(&name)])?
                    .l()?;
                let class = env.cast_local::<JClass>(class)?;
                let kept = (env.new_global_ref(&activity)?, env.new_global_ref(&class)?);
                // The activity's reference belongs to android-activity.
                let _ = activity.into_raw();
                Ok(kept)
            });
            match found {
                Ok((activity, bridge)) => Some(Self { vm, activity, bridge }),
                Err(_) => {
                    clear(&vm);
                    None
                }
            }
        }
    }

    fn clear(vm: &JavaVM) {
        let _ = vm.attach_current_thread(|env: &mut Env| -> Result<(), jni::errors::Error> {
            if env.exception_check() {
                env.exception_clear();
            }
            Ok(())
        });
    }

    impl Phone for Android {
        fn ask(&self, what: &str, with: &str) -> Option<String> {
            let answer = self.vm.attach_current_thread(|env: &mut Env| -> Result<String, jni::errors::Error> {
                let (what, with) = (env.new_string(what)?, env.new_string(with)?);
                let answer = env
                    .call_static_method(
                        &self.bridge,
                        jni_str!("ask"),
                        jni_sig!("(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
                        &[JValue::Object(&self.activity), JValue::Object(&what), JValue::Object(&with)],
                    )?
                    .l()?;
                let answer = env.cast_local::<JString>(answer)?;
                answer.try_to_string(env)
            });
            if answer.is_err() {
                clear(&self.vm);
            }
            answer.ok()
        }
    }
}
