//! JNI entry points for `com.kokannadian.lillith.NativeMemory` (android/app).
//!
//! Every entry point runs inside [`crate::crash::guard`] so no panic can
//! cross JNI. String returns are UTF-8 `byte[]` (JNI modified UTF-8 cannot
//! safely carry 4-byte emoji). Handles are safe monotonic IDs backed by
//! `Arc<Mutex<MemoryEngine>>` in [`crate::memory`].

use crate::memory::{
    closed_ok_json, empty_stats_json, handle_close, handle_open, with_handle,
};
use jni_sys::{jbyteArray, jclass, jint, jlong, jstring, JNIEnv};
use std::ffi::CStr;

unsafe fn rust_string(env: *mut JNIEnv, s: jstring) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let f = &**env;
    let chars = (f.GetStringUTFChars?)(env, s, std::ptr::null_mut());
    if chars.is_null() {
        return None;
    }
    let out = CStr::from_ptr(chars).to_string_lossy().into_owned();
    (f.ReleaseStringUTFChars?)(env, s, chars);
    Some(out)
}

unsafe fn utf8_bytes(env: *mut JNIEnv, s: &str) -> jbyteArray {
    let bytes = s.as_bytes();
    let f = &**env;
    let (Some(new), Some(set)) = (f.NewByteArray, f.SetByteArrayRegion) else {
        return std::ptr::null_mut();
    };
    let arr = new(env, bytes.len() as i32);
    if !arr.is_null() && !bytes.is_empty() {
        set(env, arr, 0, bytes.len() as i32, bytes.as_ptr() as *const i8);
    }
    arr
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nOpen(
    env: *mut JNIEnv,
    _: jclass,
    db_path: jstring,
) -> jlong {
    crate::crash::guard(0, || {
        let Some(path) = rust_string(env, db_path) else {
            return 0;
        };
        handle_open(&path)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nClose(
    _: *mut JNIEnv,
    _: jclass,
    h: jlong,
) {
    crate::crash::guard((), || handle_close(h));
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nRecall(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    user_text: jstring,
    max_chars: jint,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        let q = rust_string(env, user_text).unwrap_or_default();
        let out = with_handle(h, String::new(), |eng| eng.recall(&q, max_chars));
        utf8_bytes(env, &out)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nLearn(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    user_text: jstring,
    reply_text: jstring,
) {
    crate::crash::guard((), || {
        let u = rust_string(env, user_text).unwrap_or_default();
        let r = rust_string(env, reply_text).unwrap_or_default();
        with_handle(h, (), |eng| eng.learn(&u, &r));
    });
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nCommand(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    user_text: jstring,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        let u = rust_string(env, user_text).unwrap_or_default();
        let out = with_handle(h, String::new(), |eng| eng.command(&u));
        utf8_bytes(env, &out)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nConfirm(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    confirm_id: jstring,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        let id = rust_string(env, confirm_id).unwrap_or_default();
        let out = with_handle(h, closed_ok_json(), |eng| eng.confirm(&id));
        utf8_bytes(env, &out)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nList(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    kind: jstring,
    limit: jint,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        let k = rust_string(env, kind).unwrap_or_default();
        let out = with_handle(h, "[]".to_string(), |eng| eng.list(&k, limit));
        utf8_bytes(env, &out)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nForget(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    id: jlong,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        let out = with_handle(h, closed_ok_json(), |eng| eng.forget_id(id));
        utf8_bytes(env, &out)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nAddNote(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    text: jstring,
    source_label: jstring,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        let t = rust_string(env, text).unwrap_or_default();
        let src = rust_string(env, source_label).unwrap_or_default();
        let out = with_handle(h, closed_ok_json(), |eng| eng.add_note(&t, &src));
        utf8_bytes(env, &out)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nCompact(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        let out = with_handle(h, closed_ok_json(), |eng| eng.compact());
        utf8_bytes(env, &out)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeMemory_nStats(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        let out = with_handle(h, empty_stats_json(), |eng| eng.stats());
        utf8_bytes(env, &out)
    })
}
