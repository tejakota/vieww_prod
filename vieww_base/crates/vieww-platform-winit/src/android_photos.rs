//! Android: asking for permissions, and the photo library (UX-02).
//!
//! Two services a phone app cannot be finished without, written against the
//! activity through JNI alone — no Java source, no Gradle, no dex:
//!
//! * `AndroidPermissions` — the runtime-permission dialog, as
//!   [`Permissions`](vieww_foundation::permission::Permissions). `NativeActivity` never delivers
//!   `onRequestPermissionsResult`, so the answer is *observed*: the dialog is
//!   another activity, this one loses focus while it is up, and when focus
//!   returns the permission is simply checked again.
//! * `AndroidPhotoLibrary` — `MediaStore`, as [`PhotoLibrary`](vieww_foundation::mobile::PhotoLibrary). Listing is a
//!   `ContentResolver.query`; reading is `openFileDescriptor` + `detachFd`, so
//!   the bytes are read by Rust from a plain file descriptor and never cross
//!   JNI as a Java array; saving is an `insert` and a write to the descriptor
//!   it returns. `MediaStore` rather than `/sdcard` paths because it is the one
//!   route that works from Android 7 to 15, through scoped storage and through
//!   Android 14's "only these photos" grant.
//!
//! The name → manifest-permission table ([`manifest_permissions`]) is plain
//! data and is tested on the host.

/// The manifest permissions behind a [`Permission`](vieww_foundation::permission::Permission)
/// name on a given API level. `None` for a name this table does not know;
/// an empty list when that release needs no permission for it.
///
/// A name that already starts with `android.permission.` is passed through,
/// so an app can ask for anything it declared.
#[must_use]
pub fn manifest_permissions(name: &str, sdk: i32) -> Option<Vec<&str>> {
    Some(match name {
        // Android 14 added "select photos": the person grants a subset, the
        // full permission reads as denied and this second one as granted.
        "photos" if sdk >= 34 => vec![
            "android.permission.READ_MEDIA_IMAGES",
            "android.permission.READ_MEDIA_VISUAL_USER_SELECTED",
        ],
        "photos" if sdk >= 33 => vec!["android.permission.READ_MEDIA_IMAGES"],
        "photos" => vec!["android.permission.READ_EXTERNAL_STORAGE"],
        "camera" => vec!["android.permission.CAMERA"],
        "microphone" => vec!["android.permission.RECORD_AUDIO"],
        "notifications" if sdk >= 33 => vec!["android.permission.POST_NOTIFICATIONS"],
        "notifications" => vec![],
        "location" | "location-always" => vec!["android.permission.ACCESS_FINE_LOCATION"],
        "bluetooth" if sdk >= 31 => vec![
            "android.permission.BLUETOOTH_SCAN",
            "android.permission.BLUETOOTH_CONNECT",
        ],
        "bluetooth" => vec!["android.permission.ACCESS_FINE_LOCATION"],
        other if other.starts_with("android.permission.") => vec![other],
        _ => return None,
    })
}

/// Whether a set of per-permission answers adds up to "granted".
///
/// Every permission in the set must be held — except for photos, where
/// holding *either* is access (all of the library, or the part the person
/// selected).
#[must_use]
pub fn is_granted(name: &str, held: &[bool]) -> bool {
    if held.is_empty() {
        return true;
    }
    if name == "photos" {
        held.iter().any(|h| *h)
    } else {
        held.iter().all(|h| *h)
    }
}

/// Tell pending permission requests that the window gained or lost focus.
/// Called by the event loop; a no-op off Android.
pub(crate) fn focus_changed(focused: bool) {
    #[cfg(target_os = "android")]
    android::focus_changed(focused);
    #[cfg(not(target_os = "android"))]
    let _ = focused;
}

/// Deliver the answers to permission requests whose dialog has closed.
/// Called by the event loop once a frame; a no-op off Android.
pub(crate) fn pump() {
    #[cfg(target_os = "android")]
    android::pump();
}

#[cfg(target_os = "android")]
pub use android::{AndroidPermissions, AndroidPhotoLibrary};

#[cfg(target_os = "android")]
mod android {
    use std::cell::RefCell;
    use std::io::{Read as _, Write as _};
    use std::os::fd::FromRawFd as _;
    use std::rc::Rc;

    use jni::objects::{JObject, JObjectArray, JString, JValue};
    use jni::{jni_sig, jni_str};

    use vieww_foundation::mobile::{LibraryPhoto, PhotoLibrary};
    use vieww_foundation::permission::{Permission, PermissionState, Permissions};
    use vieww_foundation::ServiceError;

    use super::{is_granted, manifest_permissions};

    type Jni<T> = Result<T, jni::errors::Error>;

    /// Run `f` with the JNI env and the activity, on whichever thread this is.
    ///
    /// A Java exception (a `SecurityException` from a revoked grant is the
    /// ordinary one) is cleared before returning, so it cannot resurface in
    /// the next, unrelated JNI call on this thread.
    fn with_activity<T>(
        android: &crate::AndroidApp,
        f: impl FnOnce(&mut jni::Env<'_>, &JObject<'_>) -> Jni<T>,
    ) -> Result<T, ServiceError> {
        if android.vm_as_ptr().is_null() || android.activity_as_ptr().is_null() {
            return Err(ServiceError::unsupported("no activity"));
        }
        // SAFETY: both pointers belong to the running activity, are valid for
        // its lifetime from any thread, and are not kept past this call.
        let vm = unsafe { jni::JavaVM::from_raw(android.vm_as_ptr().cast()) };
        let activity_ptr = android.activity_as_ptr();
        vm.attach_current_thread(|env| {
            let activity = unsafe { JObject::from_raw(env, activity_ptr.cast()) };
            let out = f(env, &activity);
            if out.is_err() && env.exception_check() {
                env.exception_clear();
            }
            out
        })
        .map_err(|e| ServiceError::failed(format!("JNI: {e}")))
    }

    fn sdk_int(env: &mut jni::Env<'_>) -> Jni<i32> {
        env.get_static_field(
            jni_str!("android/os/Build$VERSION"),
            jni_str!("SDK_INT"),
            jni_sig!("I"),
        )?
        .i()
    }

    // ─── Permissions ─────────────────────────────────────────────────────

    /// The runtime-permission dialog.
    #[derive(Debug, Clone)]
    pub struct AndroidPermissions {
        android: crate::AndroidApp,
    }

    struct Pending {
        service: AndroidPermissions,
        permission: Permission,
        then: Rc<dyn Fn(PermissionState)>,
        /// The dialog has been seen to take focus away.
        left: bool,
        /// Focus has come back since.
        returned: bool,
    }

    thread_local! {
        static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn focus_changed(focused: bool) {
        PENDING.with(|pending| {
            for request in pending.borrow_mut().iter_mut() {
                if focused {
                    request.returned = request.left;
                } else {
                    request.left = true;
                }
            }
        });
    }

    pub(super) fn pump() {
        // Taken out first: a callback may make another request.
        let ready: Vec<Pending> = PENDING.with(|pending| {
            let mut pending = pending.borrow_mut();
            if pending.is_empty() {
                return Vec::new();
            }
            let (ready, waiting) = std::mem::take(&mut *pending)
                .into_iter()
                .partition(|request| {
                    request.returned
                        || request.service.state(request.permission) == PermissionState::Granted
                });
            *pending = waiting;
            ready
        });
        for request in ready {
            (request.then)(request.service.state(request.permission));
        }
    }

    impl AndroidPermissions {
        #[must_use]
        pub fn new(android: &crate::AndroidApp) -> Self {
            Self {
                android: android.clone(),
            }
        }

        /// Where "this permission has been asked for" is remembered. Android
        /// itself does not say whether a permission was never requested or
        /// refused for good — both read as "denied, no rationale" — so the
        /// difference is kept here, in the app's private files.
        fn asked_file(&self) -> Option<std::path::PathBuf> {
            self.android
                .internal_data_path()
                .map(|dir| dir.join("vieww-permissions-asked"))
        }

        fn was_asked(&self, permission: Permission) -> bool {
            self.asked_file()
                .and_then(|file| std::fs::read_to_string(file).ok())
                .is_some_and(|text| text.lines().any(|line| line == permission.name()))
        }

        fn mark_asked(&self, permission: Permission) {
            if self.was_asked(permission) {
                return;
            }
            if let Some(file) = self.asked_file() {
                let mut text = std::fs::read_to_string(&file).unwrap_or_default();
                text.push_str(permission.name());
                text.push('\n');
                let _ = std::fs::write(file, text);
            }
        }

        /// Open this app's page in the system Settings — the only way back
        /// from [`PermissionState::Blocked`].
        ///
        /// # Errors
        ///
        /// [`ServiceError::Failed`] if Settings would not open.
        pub fn open_settings(&self) -> Result<(), ServiceError> {
            with_activity(&self.android, |env, activity| {
                let action = env.new_string("android.settings.APPLICATION_DETAILS_SETTINGS")?;
                let intent = env.new_object(
                    jni_str!("android/content/Intent"),
                    jni_sig!("(Ljava/lang/String;)V"),
                    &[JValue::Object(&action)],
                )?;
                let package = env
                    .call_method(
                        activity,
                        jni_str!("getPackageName"),
                        jni_sig!("()Ljava/lang/String;"),
                        &[],
                    )?
                    .l()?;
                let scheme = env.new_string("package")?;
                let uri = env
                    .call_static_method(
                        jni_str!("android/net/Uri"),
                        jni_str!("fromParts"),
                        jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Landroid/net/Uri;"),
                        &[
                            JValue::Object(&scheme),
                            JValue::Object(&package),
                            JValue::Object(&JObject::null()),
                        ],
                    )?
                    .l()?;
                env.call_method(
                    &intent,
                    jni_str!("setData"),
                    jni_sig!("(Landroid/net/Uri;)Landroid/content/Intent;"),
                    &[JValue::Object(&uri)],
                )?;
                env.call_method(
                    activity,
                    jni_str!("startActivity"),
                    jni_sig!("(Landroid/content/Intent;)V"),
                    &[JValue::Object(&intent)],
                )?;
                Ok(())
            })
        }

        /// `(held, any rationale)` for a permission's manifest names.
        fn probe(&self, permission: Permission) -> Result<Option<(Vec<bool>, bool)>, ServiceError> {
            with_activity(&self.android, |env, activity| {
                let sdk = sdk_int(env)?;
                let Some(names) = manifest_permissions(permission.name(), sdk) else {
                    return Ok(None);
                };
                let mut held = Vec::with_capacity(names.len());
                let mut rationale = false;
                for name in names {
                    let name = env.new_string(name)?;
                    let status = env
                        .call_method(
                            activity,
                            jni_str!("checkSelfPermission"),
                            jni_sig!("(Ljava/lang/String;)I"),
                            &[JValue::Object(&name)],
                        )?
                        .i()?;
                    held.push(status == 0);
                    rationale |= env
                        .call_method(
                            activity,
                            jni_str!("shouldShowRequestPermissionRationale"),
                            jni_sig!("(Ljava/lang/String;)Z"),
                            &[JValue::Object(&name)],
                        )?
                        .z()?;
                }
                Ok(Some((held, rationale)))
            })
        }
    }

    impl Permissions for AndroidPermissions {
        fn state(&self, permission: Permission) -> PermissionState {
            match self.probe(permission) {
                // A permission this platform has no name for cannot be had.
                Ok(None) | Err(_) => PermissionState::Restricted,
                Ok(Some((held, _))) if is_granted(permission.name(), &held) => {
                    PermissionState::Granted
                }
                Ok(Some(_)) if !self.was_asked(permission) => PermissionState::Undetermined,
                // Refused once: Android will show the dialog again.
                Ok(Some((_, true))) => PermissionState::Denied,
                // Refused for good: only Settings can change it now.
                Ok(Some((_, false))) => PermissionState::Blocked,
            }
        }

        fn request(&self, permission: Permission, then: Rc<dyn Fn(PermissionState)>) {
            let state = self.state(permission);
            if state.is_final() || state == PermissionState::Blocked {
                // No dialog will be shown, so the answer is already known.
                then(state);
                return;
            }
            let name = permission.name();
            let asked = with_activity(&self.android, |env, activity| {
                let sdk = sdk_int(env)?;
                let names = manifest_permissions(name, sdk).unwrap_or_default();
                let array: JObjectArray<'_> = env.new_object_array(
                    names.len() as i32,
                    jni_str!("java/lang/String"),
                    JObject::null(),
                )?;
                for (i, name) in names.iter().enumerate() {
                    let name = env.new_string(name)?;
                    array.set_element(env, i, &name)?;
                }
                env.call_method(
                    activity,
                    jni_str!("requestPermissions"),
                    jni_sig!("([Ljava/lang/String;I)V"),
                    &[JValue::Object(&array), JValue::Int(0x5657)],
                )?;
                Ok(())
            });
            if asked.is_err() {
                then(state);
                return;
            }
            self.mark_asked(permission);
            PENDING.with(|pending| {
                pending.borrow_mut().push(Pending {
                    service: self.clone(),
                    permission,
                    then,
                    left: false,
                    returned: false,
                });
            });
        }
    }

    // ─── Photo library ───────────────────────────────────────────────────

    /// The device's photos, through `MediaStore`.
    #[derive(Debug, Clone)]
    pub struct AndroidPhotoLibrary {
        android: crate::AndroidApp,
    }

    impl AndroidPhotoLibrary {
        #[must_use]
        pub fn new(android: &crate::AndroidApp) -> Self {
            Self {
                android: android.clone(),
            }
        }
    }

    fn images_uri<'local>(env: &mut jni::Env<'local>) -> Jni<JObject<'local>> {
        env.get_static_field(
            jni_str!("android/provider/MediaStore$Images$Media"),
            jni_str!("EXTERNAL_CONTENT_URI"),
            jni_sig!("Landroid/net/Uri;"),
        )?
        .l()
    }

    fn resolver<'local>(
        env: &mut jni::Env<'local>,
        activity: &JObject<'_>,
    ) -> Jni<JObject<'local>> {
        env.call_method(
            activity,
            jni_str!("getContentResolver"),
            jni_sig!("()Landroid/content/ContentResolver;"),
            &[],
        )?
        .l()
    }

    /// `resolver.openFileDescriptor(uri, mode).detachFd()` — the descriptor is
    /// ours from here, and closing the `File` closes it.
    fn open_fd(
        env: &mut jni::Env<'_>,
        resolver: &JObject<'_>,
        uri: &JObject<'_>,
        mode: &str,
    ) -> Jni<Option<std::fs::File>> {
        let mode = env.new_string(mode)?;
        let pfd = env
            .call_method(
                resolver,
                jni_str!("openFileDescriptor"),
                jni_sig!("(Landroid/net/Uri;Ljava/lang/String;)Landroid/os/ParcelFileDescriptor;"),
                &[JValue::Object(uri), JValue::Object(&mode)],
            )?
            .l()?;
        if pfd.is_null() {
            return Ok(None);
        }
        let fd = env
            .call_method(&pfd, jni_str!("detachFd"), jni_sig!("()I"), &[])?
            .i()?;
        if fd < 0 {
            return Ok(None);
        }
        // SAFETY: `detachFd` transfers ownership of an open descriptor.
        Ok(Some(unsafe { std::fs::File::from_raw_fd(fd) }))
    }

    fn put_string(env: &mut jni::Env<'_>, values: &JObject<'_>, key: &str, value: &str) -> Jni<()> {
        let key = env.new_string(key)?;
        let value = env.new_string(value)?;
        env.call_method(
            values,
            jni_str!("put"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
            &[JValue::Object(&key), JValue::Object(&value)],
        )?;
        Ok(())
    }

    fn put_int(env: &mut jni::Env<'_>, values: &JObject<'_>, key: &str, value: i32) -> Jni<()> {
        let key = env.new_string(key)?;
        let boxed = env
            .call_static_method(
                jni_str!("java/lang/Integer"),
                jni_str!("valueOf"),
                jni_sig!("(I)Ljava/lang/Integer;"),
                &[JValue::Int(value)],
            )?
            .l()?;
        env.call_method(
            values,
            jni_str!("put"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/Integer;)V"),
            &[JValue::Object(&key), JValue::Object(&boxed)],
        )?;
        Ok(())
    }

    impl PhotoLibrary for AndroidPhotoLibrary {
        fn list(&self, limit: usize) -> Result<Vec<LibraryPhoto>, ServiceError> {
            with_activity(&self.android, |env, activity| {
                let resolver = resolver(env, activity)?;
                let images = images_uri(env)?;
                let columns = [
                    "_id",
                    "_display_name",
                    "date_modified",
                    "_size",
                    "width",
                    "height",
                ];
                let projection: JObjectArray<'_> = env.new_object_array(
                    columns.len() as i32,
                    jni_str!("java/lang/String"),
                    JObject::null(),
                )?;
                for (i, column) in columns.iter().enumerate() {
                    let column = env.new_string(column)?;
                    projection.set_element(env, i, &column)?;
                }
                let order = env.new_string("date_modified DESC")?;
                let cursor = env
                    .call_method(
                        &resolver,
                        jni_str!("query"),
                        jni_sig!("(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;"),
                        &[
                            JValue::Object(&images),
                            JValue::Object(&projection),
                            JValue::Object(&JObject::null()),
                            JValue::Object(&JObject::null()),
                            JValue::Object(&order),
                        ],
                    )?
                    .l()?;
                let mut photos = Vec::new();
                if cursor.is_null() {
                    return Ok(photos);
                }
                while photos.len() < limit
                    && env
                        .call_method(&cursor, jni_str!("moveToNext"), jni_sig!("()Z"), &[])?
                        .z()?
                {
                    // One frame per row: a camera roll is thousands of rows
                    // and the local-reference table is not.
                    let row = env.with_local_frame(8, |env| -> Jni<LibraryPhoto> {
                        let long = |env: &mut jni::Env<'_>, column: i32| -> Jni<i64> {
                            env.call_method(
                                &cursor,
                                jni_str!("getLong"),
                                jni_sig!("(I)J"),
                                &[JValue::Int(column)],
                            )?
                            .j()
                        };
                        let id = long(env, 0)?;
                        let modified = long(env, 2)?;
                        let size = long(env, 3)?;
                        // Null for a file the scanner has not measured:
                        // `getLong` reads that as 0, which is "unknown".
                        let width = long(env, 4)?;
                        let height = long(env, 5)?;
                        let name = env
                            .call_method(
                                &cursor,
                                jni_str!("getString"),
                                jni_sig!("(I)Ljava/lang/String;"),
                                &[JValue::Int(1)],
                            )?
                            .l()?;
                        let name = if name.is_null() {
                            format!("{id}.jpg")
                        } else {
                            env.cast_local::<JString<'_>>(name)?.try_to_string(env)?
                        };
                        Ok(LibraryPhoto {
                            uri: format!("content://media/external/images/media/{id}"),
                            name,
                            modified_secs: modified.max(0) as u64,
                            bytes: size.max(0) as u64,
                            width: width.clamp(0, i64::from(u32::MAX)) as u32,
                            height: height.clamp(0, i64::from(u32::MAX)) as u32,
                        })
                    });
                    match row {
                        Ok(photo) => photos.push(photo),
                        Err(error) => {
                            let _ =
                                env.call_method(&cursor, jni_str!("close"), jni_sig!("()V"), &[]);
                            return Err(error);
                        }
                    }
                }
                env.call_method(&cursor, jni_str!("close"), jni_sig!("()V"), &[])?;
                Ok(photos)
            })
        }

        fn read(&self, uri: &str) -> Result<Vec<u8>, ServiceError> {
            let file = with_activity(&self.android, |env, activity| {
                let resolver = resolver(env, activity)?;
                let text = env.new_string(uri)?;
                let parsed = env
                    .call_static_method(
                        jni_str!("android/net/Uri"),
                        jni_str!("parse"),
                        jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                        &[JValue::Object(&text)],
                    )?
                    .l()?;
                open_fd(env, &resolver, &parsed, "r")
            })?;
            let mut file =
                file.ok_or_else(|| ServiceError::failed("the photo could not be opened"))?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)
                .map_err(|e| ServiceError::failed(format!("reading the photo: {e}")))?;
            Ok(bytes)
        }

        fn save_image(
            &self,
            album: &str,
            name: &str,
            mime: &str,
            bytes: &[u8],
        ) -> Result<(), ServiceError> {
            // Before Android 10 an app needs WRITE_EXTERNAL_STORAGE and a
            // file path to add a picture. Say so rather than half-do it.
            let sdk = with_activity(&self.android, |env, _| sdk_int(env))?;
            if sdk < 29 {
                return Err(ServiceError::unsupported(
                    "saving to the gallery needs Android 10 or later",
                ));
            }
            with_activity(&self.android, |env, activity| {
                let resolver = resolver(env, activity)?;
                let images = images_uri(env)?;
                let values = env.new_object(
                    jni_str!("android/content/ContentValues"),
                    jni_sig!("()V"),
                    &[],
                )?;
                put_string(env, &values, "_display_name", name)?;
                put_string(env, &values, "mime_type", mime)?;
                put_string(env, &values, "relative_path", &format!("Pictures/{album}"))?;
                // Hidden from the gallery until the bytes are all there.
                put_int(env, &values, "is_pending", 1)?;
                let item = env
                    .call_method(
                        &resolver,
                        jni_str!("insert"),
                        jni_sig!("(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;"),
                        &[JValue::Object(&images), JValue::Object(&values)],
                    )?
                    .l()?;
                if item.is_null() {
                    return Ok(Err("the gallery refused a new picture"));
                }
                let written = match open_fd(env, &resolver, &item, "w")? {
                    Some(mut file) => file.write_all(bytes).and_then(|()| file.flush()).is_ok(),
                    None => false,
                };
                if !written {
                    // Do not leave an empty, pending row behind.
                    let _ = env.call_method(
                        &resolver,
                        jni_str!("delete"),
                        jni_sig!("(Landroid/net/Uri;Ljava/lang/String;[Ljava/lang/String;)I"),
                        &[
                            JValue::Object(&item),
                            JValue::Object(&JObject::null()),
                            JValue::Object(&JObject::null()),
                        ],
                    );
                    return Ok(Err("the picture could not be written"));
                }
                let done = env.new_object(
                    jni_str!("android/content/ContentValues"),
                    jni_sig!("()V"),
                    &[],
                )?;
                put_int(env, &done, "is_pending", 0)?;
                env.call_method(
                    &resolver,
                    jni_str!("update"),
                    jni_sig!("(Landroid/net/Uri;Landroid/content/ContentValues;Ljava/lang/String;[Ljava/lang/String;)I"),
                    &[
                        JValue::Object(&item),
                        JValue::Object(&done),
                        JValue::Object(&JObject::null()),
                        JValue::Object(&JObject::null()),
                    ],
                )?;
                Ok(Ok(()))
            })?
            .map_err(ServiceError::failed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_map_to_the_permission_each_release_uses() {
        assert_eq!(
            manifest_permissions("photos", 30).unwrap(),
            ["android.permission.READ_EXTERNAL_STORAGE"]
        );
        assert_eq!(
            manifest_permissions("photos", 33).unwrap(),
            ["android.permission.READ_MEDIA_IMAGES"]
        );
        assert_eq!(manifest_permissions("photos", 34).unwrap().len(), 2);
    }

    #[test]
    fn a_permission_a_release_does_not_have_needs_no_asking() {
        assert!(manifest_permissions("notifications", 32)
            .unwrap()
            .is_empty());
        assert!(is_granted("notifications", &[]));
    }

    #[test]
    fn unknown_names_are_refused_and_manifest_names_pass_through() {
        assert!(manifest_permissions("teleport", 34).is_none());
        assert_eq!(
            manifest_permissions("android.permission.NFC", 34).unwrap(),
            ["android.permission.NFC"]
        );
    }

    /// Android 14: "select photos" leaves the full permission denied and the
    /// partial one granted — that is access, and must read as granted.
    #[test]
    fn a_partial_photo_grant_counts_and_a_partial_bluetooth_one_does_not() {
        assert!(is_granted("photos", &[false, true]));
        assert!(!is_granted("photos", &[false, false]));
        assert!(!is_granted("bluetooth", &[true, false]));
        assert!(is_granted("bluetooth", &[true, true]));
    }
}
