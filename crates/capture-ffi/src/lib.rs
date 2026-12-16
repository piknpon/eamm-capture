#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::{
    ffi::{CStr, CString},
    os::raw::c_char,
    ptr,
    sync::Arc,
};

use capture_core::{capture::PixelRect, CaptureEngine};

pub struct CaptureEngineHandle {
    inner: CaptureEngine,
}

pub struct CaptureImageHandle {
    _buf: Arc<[u8]>,
}

#[repr(C)]
pub struct CaptureFrameView {
    pub handle: *mut CaptureImageHandle,
    pub data: *const u8,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
}

fn cstr_to_str<'a>(ptr: *const c_char) -> &'a str {
    if ptr.is_null() {
        return "";
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap_or("")
}

fn to_cstring_ptr(s: &str) -> *mut c_char {
    CString::new(s)
        .map(CString::into_raw)
        .unwrap_or(ptr::null_mut())
}

fn write_err(err_out: *mut *mut c_char, msg: &str) {
    if !err_out.is_null() {
        unsafe {
            *err_out = to_cstring_ptr(msg);
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_init_logging() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .try_init();
}

#[no_mangle]
pub extern "C" fn capture_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_engine_create(err_out: *mut *mut c_char) -> *mut CaptureEngineHandle {
    match CaptureEngine::new() {
        Ok(inner) => Box::into_raw(Box::new(CaptureEngineHandle { inner })),
        Err(e) => {
            write_err(err_out, &e.to_string());
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_engine_destroy(engine: *mut CaptureEngineHandle) {
    if !engine.is_null() {
        unsafe {
            drop(Box::from_raw(engine));
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_freeze_all(
    engine: *mut CaptureEngineHandle,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return -1;
    }
    let eng = unsafe { &(*engine).inner };
    match eng.freeze_all_outputs() {
        Ok(count) => count as i32,
        Err(e) => {
            write_err(err_out, &e.to_string());
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_outputs_json(engine: *mut CaptureEngineHandle) -> *mut c_char {
    if engine.is_null() {
        return to_cstring_ptr("[]");
    }
    let eng = unsafe { &(*engine).inner };
    let json = serde_json::to_string(&eng.outputs()).unwrap_or_else(|_| "[]".into());
    to_cstring_ptr(&json)
}

#[no_mangle]
pub extern "C" fn capture_windows_json(engine: *mut CaptureEngineHandle) -> *mut c_char {
    if engine.is_null() {
        return to_cstring_ptr("[]");
    }
    let eng = unsafe { &(*engine).inner };
    let json = serde_json::to_string(&eng.windows()).unwrap_or_else(|_| "[]".into());
    to_cstring_ptr(&json)
}

#[no_mangle]
pub extern "C" fn capture_theme_json(engine: *mut CaptureEngineHandle) -> *mut c_char {
    if engine.is_null() {
        return to_cstring_ptr("{}");
    }
    let eng = unsafe { &(*engine).inner };
    let json = serde_json::to_string(&eng.theme()).unwrap_or_else(|_| "{}".into());
    to_cstring_ptr(&json)
}

#[no_mangle]
pub extern "C" fn capture_reload_theme_json(engine: *mut CaptureEngineHandle) -> *mut c_char {
    if engine.is_null() {
        return to_cstring_ptr("{}");
    }
    let eng = unsafe { &(*engine).inner };
    let json = serde_json::to_string(&eng.reload_theme()).unwrap_or_else(|_| "{}".into());
    to_cstring_ptr(&json)
}

#[no_mangle]
pub extern "C" fn capture_get_frozen_frame(
    engine: *mut CaptureEngineHandle,
    output_name: *const c_char,
    out_view: *mut CaptureFrameView,
) -> i32 {
    if engine.is_null() || out_view.is_null() {
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    let name = cstr_to_str(output_name);
    let Some(frame) = eng.get_frozen_frame(name) else {
        return 0;
    };

    let data_ptr = frame.rgba.as_ptr();
    let handle = Box::into_raw(Box::new(CaptureImageHandle { _buf: frame.rgba }));
    unsafe {
        *out_view = CaptureFrameView {
            handle,
            data: data_ptr,
            width: frame.width,
            height: frame.height,
            stride: frame.width.saturating_mul(4),
        };
    }
    1
}

#[no_mangle]
pub extern "C" fn capture_image_handle_release(handle: *mut CaptureImageHandle) {
    if !handle.is_null() {
        unsafe {
            drop(Box::from_raw(handle));
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_crop_and_copy(
    engine: *mut CaptureEngineHandle,
    output_name: *const c_char,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    let name = cstr_to_str(output_name);
    let rect = PixelRect {
        x,
        y,
        width,
        height,
    };
    match eng.crop_and_copy(name, rect) {
        Ok(_) => 1,
        Err(e) => {
            write_err(err_out, &e.to_string());
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_crop_and_save(
    engine: *mut CaptureEngineHandle,
    output_name: *const c_char,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    err_out: *mut *mut c_char,
) -> *mut c_char {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return ptr::null_mut();
    }
    let eng = unsafe { &(*engine).inner };
    let name = cstr_to_str(output_name);
    let rect = PixelRect {
        x,
        y,
        width,
        height,
    };
    match eng.crop_and_save(name, rect) {
        Ok(path) => to_cstring_ptr(&path.to_string_lossy()),
        Err(e) => {
            write_err(err_out, &e.to_string());
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_fullscreen_direct(
    engine: *mut CaptureEngineHandle,
    err_out: *mut *mut c_char,
) -> *mut c_char {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return ptr::null_mut();
    }
    let eng = unsafe { &(*engine).inner };
    match eng.capture_fullscreen_direct() {
        Ok(path) => to_cstring_ptr(&path.to_string_lossy()),
        Err(e) => {
            write_err(err_out, &e.to_string());
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_open_editor_from_crop(
    engine: *mut CaptureEngineHandle,
    output_name: *const c_char,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    let name = cstr_to_str(output_name);
    match eng.open_editor_from_crop(
        name,
        PixelRect {
            x,
            y,
            width,
            height,
        },
    ) {
        Ok(()) => 1,
        Err(e) => {
            write_err(err_out, &e.to_string());
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_get_editor_frame(
    engine: *mut CaptureEngineHandle,
    out_view: *mut CaptureFrameView,
) -> i32 {
    if engine.is_null() || out_view.is_null() {
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    let Some(frame) = eng.get_editor_frame() else {
        return 0;
    };
    let data_ptr = frame.rgba.as_ptr();
    let handle = Box::into_raw(Box::new(CaptureImageHandle { _buf: frame.rgba }));
    unsafe {
        *out_view = CaptureFrameView {
            handle,
            data: data_ptr,
            width: frame.width,
            height: frame.height,
            stride: frame.width.saturating_mul(4),
        };
    }
    1
}

#[no_mangle]
pub extern "C" fn capture_editor_state_json(engine: *mut CaptureEngineHandle) -> *mut c_char {
    if engine.is_null() {
        return to_cstring_ptr("{}");
    }
    let eng = unsafe { &(*engine).inner };
    let json = serde_json::to_string(&eng.editor_state()).unwrap_or_else(|_| "{}".into());
    to_cstring_ptr(&json)
}

#[no_mangle]
pub extern "C" fn capture_editor_add_annotation(
    engine: *mut CaptureEngineHandle,
    json: *const c_char,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    let raw = cstr_to_str(json);
    match serde_json::from_str(raw) {
        Ok(cmd) => match eng.editor_add_annotation(cmd) {
            Ok(()) => 1,
            Err(e) => {
                write_err(err_out, &e.to_string());
                0
            }
        },
        Err(e) => {
            write_err(err_out, &format!("invalid annotation json: {e}"));
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_editor_undo(engine: *mut CaptureEngineHandle) -> i32 {
    if engine.is_null() {
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    i32::from(eng.editor_undo().unwrap_or(false))
}

#[no_mangle]
pub extern "C" fn capture_editor_redo(engine: *mut CaptureEngineHandle) -> i32 {
    if engine.is_null() {
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    i32::from(eng.editor_redo().unwrap_or(false))
}

#[no_mangle]
pub extern "C" fn capture_editor_clear(engine: *mut CaptureEngineHandle) -> i32 {
    if engine.is_null() {
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    i32::from(eng.editor_clear().is_ok())
}

#[no_mangle]
pub extern "C" fn capture_editor_set_polish(
    engine: *mut CaptureEngineHandle,
    json: *const c_char,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    let raw = cstr_to_str(json);
    match serde_json::from_str(raw) {
        Ok(cfg) => match eng.editor_set_polish(cfg) {
            Ok(()) => 1,
            Err(e) => {
                write_err(err_out, &e.to_string());
                0
            }
        },
        Err(e) => {
            write_err(err_out, &format!("invalid polish json: {e}"));
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_editor_copy(
    engine: *mut CaptureEngineHandle,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    match eng.editor_copy() {
        Ok(_) => 1,
        Err(e) => {
            write_err(err_out, &e.to_string());
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_editor_save(
    engine: *mut CaptureEngineHandle,
    format: *const c_char,
    err_out: *mut *mut c_char,
) -> *mut c_char {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return ptr::null_mut();
    }
    let eng = unsafe { &(*engine).inner };
    let fmt = cstr_to_str(format);
    match eng.editor_save(fmt) {
        Ok(path) => to_cstring_ptr(&path.to_string_lossy()),
        Err(e) => {
            write_err(err_out, &e.to_string());
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_open_editor_from_file(
    engine: *mut CaptureEngineHandle,
    file_path: *const c_char,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    let path = std::path::Path::new(cstr_to_str(file_path));
    match eng.open_editor_from_file(path) {
        Ok(()) => 1,
        Err(e) => {
            write_err(err_out, &e.to_string());
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_editor_rotate_90(
    engine: *mut CaptureEngineHandle,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    match eng.editor_rotate_90() {
        Ok(()) => 1,
        Err(e) => {
            write_err(err_out, &e.to_string());
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_editor_flip_h(
    engine: *mut CaptureEngineHandle,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    match eng.editor_flip_h() {
        Ok(()) => 1,
        Err(e) => {
            write_err(err_out, &e.to_string());
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_editor_crop_norm(
    engine: *mut CaptureEngineHandle,
    nx: f32,
    ny: f32,
    nw: f32,
    nh: f32,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    match eng.editor_crop_norm(nx, ny, nw, nh) {
        Ok(()) => 1,
        Err(e) => {
            write_err(err_out, &e.to_string());
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_editor_save_overwrite(
    engine: *mut CaptureEngineHandle,
    err_out: *mut *mut c_char,
) -> *mut c_char {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return ptr::null_mut();
    }
    let eng = unsafe { &(*engine).inner };
    match eng.editor_save_overwrite() {
        Ok(path) => to_cstring_ptr(&path.to_string_lossy()),
        Err(e) => {
            write_err(err_out, &e.to_string());
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_crop_and_ocr(
    engine: *mut CaptureEngineHandle,
    output_name: *const c_char,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    err_out: *mut *mut c_char,
) -> *mut c_char {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return ptr::null_mut();
    }
    let eng = unsafe { &(*engine).inner };
    let name = cstr_to_str(output_name);
    match eng.crop_and_ocr(
        name,
        PixelRect {
            x,
            y,
            width,
            height,
        },
    ) {
        Ok(text) => to_cstring_ptr(&text),
        Err(e) => {
            write_err(err_out, &e.to_string());
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_editor_ocr(
    engine: *mut CaptureEngineHandle,
    err_out: *mut *mut c_char,
) -> *mut c_char {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return ptr::null_mut();
    }
    let eng = unsafe { &(*engine).inner };
    match eng.editor_run_ocr() {
        Ok(text) => to_cstring_ptr(&text),
        Err(e) => {
            write_err(err_out, &e.to_string());
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_start_recording(
    engine: *mut CaptureEngineHandle,
    req_json: *const c_char,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return 0;
    }
    let eng = unsafe { &(*engine).inner };
    let raw = cstr_to_str(req_json);
    match serde_json::from_str(raw) {
        Ok(req) => match eng.start_recording(&req) {
            Ok(()) => 1,
            Err(e) => {
                write_err(err_out, &e.to_string());
                0
            }
        },
        Err(e) => {
            write_err(err_out, &format!("invalid record request: {e}"));
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_run_record_worker(
    engine: *mut CaptureEngineHandle,
    req_json: *const c_char,
    err_out: *mut *mut c_char,
) -> *mut c_char {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return ptr::null_mut();
    }
    let eng = unsafe { &(*engine).inner };
    let raw = cstr_to_str(req_json);
    match eng.run_record_worker_json(raw) {
        Ok(path) => to_cstring_ptr(&path.to_string_lossy()),
        Err(e) => {
            write_err(err_out, &e.to_string());
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn capture_stop_recording(
    engine: *mut CaptureEngineHandle,
    err_out: *mut *mut c_char,
) -> i32 {
    if engine.is_null() {
        write_err(err_out, "null engine");
        return -1;
    }
    let eng = unsafe { &(*engine).inner };
    match eng.stop_recording() {
        Ok(stopped) => i32::from(stopped),
        Err(e) => {
            write_err(err_out, &e.to_string());
            -1
        }
    }
}
