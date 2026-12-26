//! JNI entry points for `com.kokannadian.lillith.NativeEngine` (android/app).
//!
//! Every call comes from the overlay service's main (UI) thread; the
//! handle is a boxed `Mutex<Engine>` so a stray call from another thread is
//! still safe. Strings coming back to Java are UTF-8 `byte[]` (JNI's
//! modified UTF-8 can't carry emoji). Every entry point runs inside
//! [`crate::crash::guard`]: a panic is logged to the crash log and the call
//! returns a neutral value instead of unwinding into Java (which aborts).

use crate::engine::{Engine, EngineOptions, Touch};
use jni_sys::{
    jboolean, jbyteArray, jclass, jfloat, jint, jlong, jobject, jstring, JNIEnv, JNI_FALSE,
    JNI_TRUE,
};
use std::ffi::CStr;
use std::sync::Mutex;

type Handle = Mutex<Engine>;

unsafe fn engine<'a>(h: jlong) -> Option<std::sync::MutexGuard<'a, Engine>> {
    if h == 0 {
        return None;
    }
    let m = &*(h as *const Handle);
    // A panic caught by `guard` while the engine was locked poisons it; keep going.
    Some(m.lock().unwrap_or_else(|e| e.into_inner()))
}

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

unsafe fn byte_array(env: *mut JNIEnv, bytes: &[u8]) -> jbyteArray {
    let f = &**env;
    let (Some(new), Some(set)) = (f.NewByteArray, f.SetByteArrayRegion) else {
        return std::ptr::null_mut();
    };
    let arr = new(env, bytes.len() as i32);
    if !arr.is_null() {
        set(env, arr, 0, bytes.len() as i32, bytes.as_ptr() as *const i8);
    }
    arr
}

fn b(v: bool) -> jboolean {
    if v {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nCreate(
    env: *mut JNIEnv,
    _: jclass,
    manifest: jstring,
    density: jfloat,
    size: jfloat,
    config_toml: jstring,
    seed: jlong,
) -> jlong {
    crate::crash::guard(0, || {
        let Some(manifest) = rust_string(env, manifest) else {
            return 0;
        };
        let mut opts = EngineOptions::new(manifest, density);
        opts.size = size;
        opts.seed = seed as u64;
        if let Some(cfg) = rust_string(env, config_toml).and_then(|t| toml_config(&t)) {
            opts.config = cfg;
        }
        match Engine::load(opts) {
            Ok(e) => Box::into_raw(Box::new(Mutex::new(e))) as jlong,
            Err(_) => 0,
        }
    })
}

fn toml_config(text: &str) -> Option<lillith_core::config::Config> {
    lillith_core::config::Config::from_toml_str(text).ok()
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nDestroy(
    _: *mut JNIEnv,
    _: jclass,
    h: jlong,
) {
    crate::crash::guard((), || {
        if h != 0 {
            drop(Box::from_raw(h as *mut Handle));
        }
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nSetScreen(
    _: *mut JNIEnv,
    _: jclass,
    h: jlong,
    w: jint,
    hgt: jint,
) {
    crate::crash::guard((), || {
        if let Some(mut e) = engine(h) {
            e.set_screen(w.max(1) as u32, hgt.max(1) as u32);
        }
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nTick(
    _: *mut JNIEnv,
    _: jclass,
    h: jlong,
    dt: jfloat,
) -> jboolean {
    crate::crash::guard(JNI_FALSE, || b(engine(h).is_some_and(|mut e| e.tick(dt))))
}

/// Packs `[width, height, left, top]` into one call per frame.
#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nGeometry(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    out: jni_sys::jintArray,
) {
    crate::crash::guard((), || {
        let Some(e) = engine(h) else { return };
        let (w, hh) = e.size();
        let (x, y) = e.position();
        let v = [w as jint, hh as jint, x, y];
        let f = &**env;
        if let Some(set) = f.SetIntArrayRegion {
            set(env, out, 0, 4, v.as_ptr());
        }
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nCopyPixels(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    buf: jobject,
) -> jboolean {
    crate::crash::guard(JNI_FALSE, || {
        let Some(e) = engine(h) else {
            return JNI_FALSE;
        };
        let f = &**env;
        let (Some(addr), Some(cap)) = (f.GetDirectBufferAddress, f.GetDirectBufferCapacity) else {
            return JNI_FALSE;
        };
        let p = addr(env, buf) as *mut u8;
        let n = cap(env, buf);
        let px = e.pixels();
        if p.is_null() || n < px.len() as i64 {
            return JNI_FALSE;
        }
        std::ptr::copy_nonoverlapping(px.as_ptr(), p, px.len());
        JNI_TRUE
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nTouch(
    _: *mut JNIEnv,
    _: jclass,
    h: jlong,
    phase: jint,
    sx: jfloat,
    sy: jfloat,
) -> jboolean {
    crate::crash::guard(JNI_FALSE, || {
        let phase = match phase {
            0 => Touch::Down,
            1 => Touch::Up,
            2 => Touch::Move,
            _ => Touch::Cancel,
        };
        b(engine(h).is_some_and(|mut e| e.touch(phase, sx, sy)))
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nTakeRequests(
    _: *mut JNIEnv,
    _: jclass,
    h: jlong,
) -> jint {
    crate::crash::guard(0, || engine(h).map_or(0, |mut e| e.take_requests() as jint))
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nTakeSay(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        match engine(h).and_then(|mut e| e.take_say()) {
            Some(s) => byte_array(env, s.as_bytes()),
            None => std::ptr::null_mut(),
        }
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nReact(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    clip: jstring,
) -> jboolean {
    crate::crash::guard(JNI_FALSE, || {
        let Some(clip) = rust_string(env, clip) else {
            return JNI_FALSE;
        };
        b(engine(h).is_some_and(|mut e| e.react(&clip)))
    })
}

/// Pins one clip as her looping pose; a null/empty/unknown name goes back
/// to the automatic idle cycle (false for an unknown name).
#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nSetPinned(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    clip: jstring,
) -> jboolean {
    crate::crash::guard(JNI_FALSE, || {
        let name = rust_string(env, clip).filter(|c| !c.is_empty());
        b(engine(h).is_some_and(|mut e| e.set_pinned(name.as_deref())))
    })
}

/// Applies the seasonal_outfit setting ("auto" / "off" / an outfit id) and
/// returns the outfit now worn ("" = base outfit).
#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nSetOutfit(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
    setting: jstring,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        let setting = rust_string(env, setting).unwrap_or_default();
        match engine(h) {
            Some(mut e) => {
                let worn = e.set_outfit_setting(&setting).unwrap_or_default();
                byte_array(env, worn.as_bytes())
            }
            None => std::ptr::null_mut(),
        }
    })
}

/// The outfits she can wear: id, name and 1/0 (clips installed), tab
/// separated, one outfit per line (UTF-8).
#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nOutfits(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || match engine(h) {
        Some(e) => byte_array(env, e.outfit_list().as_bytes()),
        None => std::ptr::null_mut(),
    })
}

/// The clips she can play now, one name per line (UTF-8).
#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nClipNames(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || match engine(h) {
        Some(e) => byte_array(env, e.clip_names().join("\n").as_bytes()),
        None => std::ptr::null_mut(),
    })
}

/// The clip on screen now and whether she is asleep: "<clip>\t0|1" (UTF-8).
#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nCurrentClip(
    env: *mut JNIEnv,
    _: jclass,
    h: jlong,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || match engine(h) {
        Some(e) => byte_array(env, e.current_clip().as_bytes()),
        None => std::ptr::null_mut(),
    })
}

/// Installs the panic hook that appends to the app's shared crash log
/// (`CrashLog.java`). Called once from `LillithApp.onCreate`.
#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nInstallCrashLog(
    env: *mut JNIEnv,
    _: jclass,
    path: jstring,
) {
    crate::crash::guard((), || {
        if let Some(path) = rust_string(env, path) {
            crate::crash::install(path);
        }
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_kokannadian_lillith_NativeEngine_nSystemPrompt(
    env: *mut JNIEnv,
    _: jclass,
) -> jbyteArray {
    crate::crash::guard(std::ptr::null_mut(), || {
        byte_array(env, crate::system_prompt().as_bytes())
    })
}
