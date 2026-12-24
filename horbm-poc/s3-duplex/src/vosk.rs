//! Optional Vosk ear. dlopen, same symbols as `crates/galion-asr-vosk`
//! (`vosk_api.h`, Apache-2.0). Not linked. `vosk_gpu_init` is not called.
//!
//! A missing library or model returns an error. The caller does not invent
//! a transcript. Threads: the process should already have called
//! [`crate::cap_blas_threads`] so OpenMP stays at 2.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;

use crate::partials::Partials;
use crate::SAMPLE_RATE;

const RTLD_NOW: c_int = 2;

/// Streaming recognizer. One model, one recognizer, one thread.
pub struct VoskPartials {
    ffi: Ffi,
    model: *mut c_void,
    rec: *mut c_void,
    last: String,
}

impl VoskPartials {
    /// `model_dir` needs `am/final.mdl` and `conf/model.conf`.
    /// `lib` is `libvosk.so`, or None to try the usual names.
    pub fn open(model_dir: &Path, lib: Option<&Path>) -> Result<Self, String> {
        if !model_dir.join("am/final.mdl").is_file() || !model_dir.join("conf/model.conf").is_file()
        {
            return Err(format!(
                "Vosk model not found at {} (need am/final.mdl and conf/model.conf). No transcript was invented.",
                model_dir.display()
            ));
        }
        crate::cap_blas_threads();
        let ffi = Ffi::open(lib)?;
        ffi.set_log_level(-1);
        let model = ffi.model_new(model_dir)?;
        let rec = ffi.recognizer_new(model, SAMPLE_RATE as f32)?;
        if rec.is_null() {
            ffi.model_free(model);
            return Err("vosk_recognizer_new returned null. No transcript was invented.".into());
        }
        ffi.set_words(rec, 0);
        Ok(Self {
            ffi,
            model,
            rec,
            last: String::new(),
        })
    }

    /// Drop this take's recognizer and open a new one. The model stays.
    fn fresh(&mut self) {
        self.last.clear();
        let previous = self.rec;
        match self.ffi.recognizer_new(self.model, SAMPLE_RATE as f32) {
            Ok(rec) if !rec.is_null() => {
                if !previous.is_null() {
                    self.ffi.recognizer_free(previous);
                }
                self.ffi.set_words(rec, 0);
                self.rec = rec;
            }
            _ => {
                if !previous.is_null() {
                    self.ffi.reset(previous);
                }
            }
        }
    }
}

impl Drop for VoskPartials {
    fn drop(&mut self) {
        self.ffi.recognizer_free(self.rec);
        self.ffi.model_free(self.model);
        self.rec = std::ptr::null_mut();
        self.model = std::ptr::null_mut();
    }
}

impl Partials for VoskPartials {
    fn finish_utterance(&mut self) -> String {
        if self.rec.is_null() {
            return std::mem::take(&mut self.last);
        }
        let heard = std::mem::take(&mut self.last);
        // The partial is already the line. `final_result` flushes the
        // lattice and is the wait between the pause and the first mouth
        // samples. Reset drops that lattice.
        if !heard.is_empty() {
            self.ffi.reset(self.rec);
            return heard;
        }
        json_string(&self.ffi.final_result(self.rec), "text")
    }

    fn reset(&mut self) {
        // A new HTTP take must not keep the previous lattice. Reset can
        // leave a sticky hypothesis on some libvosk builds, so this drops
        // the recognizer and opens a fresh one on the same model.
        self.fresh();
    }

    fn push_frame(&mut self, pcm: &[i16], _t_ms: u64) -> String {
        if self.rec.is_null() {
            return String::new();
        }
        let rc = match self.ffi.accept_s(self.rec, pcm) {
            Ok(rc) => rc,
            Err(_) => return self.last.clone(),
        };
        let partial = json_string(&self.ffi.partial(self.rec), "partial");
        let text = if partial.is_empty() && rc == 1 {
            json_string(&self.ffi.result(self.rec), "text")
        } else {
            partial
        };
        if !text.is_empty() {
            self.last = text;
        }
        self.last.clone()
    }
}

/// Pull a JSON string value for `key`. Libvosk partials are plain words.
fn json_string(blob: &str, key: &str) -> String {
    let needle = format!("\"{key}\"");
    let Some(at) = blob.find(&needle) else {
        return String::new();
    };
    let rest = &blob[at + needle.len()..];
    let Some(colon) = rest.find(':') else {
        return String::new();
    };
    let rest = rest[colon + 1..].trim_start();
    let Some(rest) = rest.strip_prefix('"') else {
        return String::new();
    };
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(escaped) = chars.next() {
                out.push(escaped);
            }
            continue;
        }
        if ch == '"' {
            break;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

struct Ffi {
    model_new: ModelNew,
    model_free: ModelFree,
    rec_new: RecNew,
    set_words: SetWords,
    accept: AcceptS,
    result: ResultFn,
    final_result: ResultFn,
    partial: ResultFn,
    reset: ResetFn,
    rec_free: RecFree,
    set_log: SetLog,
    // Leaked for the process so the function pointers stay mapped.
    _lib: *mut c_void,
}

type ModelNew = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type ModelFree = unsafe extern "C" fn(*mut c_void);
type RecNew = unsafe extern "C" fn(*mut c_void, f32) -> *mut c_void;
type SetWords = unsafe extern "C" fn(*mut c_void, c_int);
type AcceptS = unsafe extern "C" fn(*mut c_void, *const i16, c_int) -> c_int;
type ResultFn = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type ResetFn = unsafe extern "C" fn(*mut c_void);
type RecFree = unsafe extern "C" fn(*mut c_void);
type SetLog = unsafe extern "C" fn(c_int);

impl Ffi {
    fn open(explicit: Option<&Path>) -> Result<Self, String> {
        let mut names: Vec<String> = Vec::new();
        if let Some(path) = explicit {
            names.push(path.display().to_string());
        }
        if let Ok(path) = std::env::var("GALION_VOSK_LIB") {
            if !path.is_empty() {
                names.push(path);
            }
        }
        names.push("libvosk.so".into());
        names.push("libvosk.so.1".into());
        let mut errors = Vec::new();
        for name in &names {
            match dlopen_one(name) {
                Ok(handle) => return Self::bind(handle),
                Err(err) => errors.push(format!("{name}: {err}")),
            }
        }
        Err(format!(
            "libvosk could not be loaded ({}). Set GALION_VOSK_LIB. CPU only. No transcript was invented.",
            errors.join("; ")
        ))
    }

    fn bind(handle: *mut c_void) -> Result<Self, String> {
        // SAFETY: symbol signatures match vosk_api.h. The handle is kept in `_lib`.
        unsafe {
            Ok(Self {
                model_new: std::mem::transmute::<*mut c_void, ModelNew>(sym(
                    handle,
                    "vosk_model_new",
                )?),
                model_free: std::mem::transmute::<*mut c_void, ModelFree>(sym(
                    handle,
                    "vosk_model_free",
                )?),
                rec_new: std::mem::transmute::<*mut c_void, RecNew>(sym(
                    handle,
                    "vosk_recognizer_new",
                )?),
                set_words: std::mem::transmute::<*mut c_void, SetWords>(sym(
                    handle,
                    "vosk_recognizer_set_words",
                )?),
                accept: std::mem::transmute::<*mut c_void, AcceptS>(sym(
                    handle,
                    "vosk_recognizer_accept_waveform_s",
                )?),
                result: std::mem::transmute::<*mut c_void, ResultFn>(sym(
                    handle,
                    "vosk_recognizer_result",
                )?),
                final_result: std::mem::transmute::<*mut c_void, ResultFn>(sym(
                    handle,
                    "vosk_recognizer_final_result",
                )?),
                partial: std::mem::transmute::<*mut c_void, ResultFn>(sym(
                    handle,
                    "vosk_recognizer_partial_result",
                )?),
                reset: std::mem::transmute::<*mut c_void, ResetFn>(sym(
                    handle,
                    "vosk_recognizer_reset",
                )?),
                rec_free: std::mem::transmute::<*mut c_void, RecFree>(sym(
                    handle,
                    "vosk_recognizer_free",
                )?),
                set_log: std::mem::transmute::<*mut c_void, SetLog>(sym(
                    handle,
                    "vosk_set_log_level",
                )?),
                _lib: handle,
            })
        }
    }

    fn set_log_level(&self, level: c_int) {
        // SAFETY: the symbol takes an int and has no pointer.
        unsafe { (self.set_log)(level) }
    }

    fn model_new(&self, path: &Path) -> Result<*mut c_void, String> {
        let text = path.display().to_string();
        let c = CString::new(text).map_err(|_| "model path contains a nul")?;
        // SAFETY: `c` is a valid C string for the duration of the call.
        let model = unsafe { (self.model_new)(c.as_ptr()) };
        if model.is_null() {
            Err(format!(
                "vosk_model_new returned null for {}. No transcript was invented.",
                path.display()
            ))
        } else {
            Ok(model)
        }
    }

    fn model_free(&self, model: *mut c_void) {
        if !model.is_null() {
            // SAFETY: `model` came from `model_new` in this process.
            unsafe { (self.model_free)(model) }
        }
    }

    fn recognizer_new(&self, model: *mut c_void, rate: f32) -> Result<*mut c_void, String> {
        // SAFETY: `model` is live until `model_free`.
        Ok(unsafe { (self.rec_new)(model, rate) })
    }

    fn set_words(&self, rec: *mut c_void, on: c_int) {
        // SAFETY: `rec` is a live recognizer.
        unsafe { (self.set_words)(rec, on) }
    }

    fn accept_s(&self, rec: *mut c_void, pcm: &[i16]) -> Result<c_int, String> {
        if pcm.len() > c_int::MAX as usize {
            return Err("frame too large".into());
        }
        // SAFETY: `pcm` is live s16 mono. Length is the sample count the `_s` symbol expects.
        let rc = unsafe { (self.accept)(rec, pcm.as_ptr(), pcm.len() as c_int) };
        if rc < 0 {
            Err("vosk_recognizer_accept_waveform_s failed. No transcript was invented.".into())
        } else {
            Ok(rc)
        }
    }

    fn partial(&self, rec: *mut c_void) -> String {
        // SAFETY: libvosk returns a NUL-terminated string valid until the next call on this recognizer.
        cstr(unsafe { (self.partial)(rec) })
    }

    fn result(&self, rec: *mut c_void) -> String {
        cstr(unsafe { (self.result)(rec) })
    }

    fn final_result(&self, rec: *mut c_void) -> String {
        // SAFETY: same as `result`. libvosk resets the recognizer.
        cstr(unsafe { (self.final_result)(rec) })
    }

    fn reset(&self, rec: *mut c_void) {
        // SAFETY: `rec` is a live recognizer. This drops the lattice.
        // It does not decode it, so it does not stall the mouth.
        unsafe { (self.reset)(rec) }
    }

    fn recognizer_free(&self, rec: *mut c_void) {
        if !rec.is_null() {
            // SAFETY: `rec` came from `recognizer_new`.
            unsafe { (self.rec_free)(rec) }
        }
    }
}

fn cstr(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: pointer is a libvosk C string. Copied before the next call.
    unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() }
}

fn dlopen_one(name: &str) -> Result<*mut c_void, String> {
    let c = CString::new(name).map_err(|_| "library path contains a nul".to_string())?;
    // SAFETY: `c` is a valid C string. RTLD_NOW is the glibc flag.
    let handle = unsafe { dlopen(c.as_ptr(), RTLD_NOW) };
    if handle.is_null() {
        Err(last_dl_error())
    } else {
        Ok(handle)
    }
}

fn sym(handle: *mut c_void, name: &str) -> Result<*mut c_void, String> {
    let c = CString::new(name).map_err(|_| format!("bad symbol {name}"))?;
    // SAFETY: `handle` came from dlopen. `dlerror` is cleared first.
    unsafe {
        dlerror();
        let ptr = dlsym(handle, c.as_ptr());
        if ptr.is_null() {
            Err(format!("symbol {name}: {}", last_dl_error()))
        } else {
            Ok(ptr)
        }
    }
}

fn last_dl_error() -> String {
    // SAFETY: dlerror returns null or a thread-local C string.
    unsafe {
        let ptr = dlerror();
        if ptr.is_null() {
            "unknown dlopen error".into()
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }
}

extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *mut c_char;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_blob_yields_the_words_and_a_missing_key_is_empty() {
        assert_eq!(
            json_string("{\n  \"partial\" : \"where is the kettle\"\n}", "partial"),
            "where is the kettle"
        );
        assert_eq!(json_string("{\"text\": \"\"}", "partial"), "");
    }
}
