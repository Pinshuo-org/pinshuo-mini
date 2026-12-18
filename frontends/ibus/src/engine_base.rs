//! Hands libibus's `IBusEngine` to glib-rs's subclassing machinery: the wrapper type, virtual function forwarding, and what the engine sends to the input context.
//!
//! Every virtual function entry catches panics: a Rust panic must not unwind through C frames back into libibus (that is undefined behavior). After catching one, the function returns "not handled".
//! The engine is only called on the GLib main thread, so `RefCell` is enough for the subclass state.

use std::ffi::{c_uint, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

use glib::subclass::prelude::*;
use glib::translate::*;

use crate::ffi;

glib::wrapper! {
    pub struct IBusEngine(Object<ffi::IBusEngine, ffi::IBusEngineClass>);
    match fn {
        type_ => || ffi::ibus_engine_get_type(),
    }
}

/// Virtual functions implemented by the subclass. The defaults do nothing (keys are not handled).
pub trait IBusEngineImpl: ObjectImpl {
    fn process_key_event(&self, _keyval: u32, _keycode: u32, _state: u32) -> bool {
        false
    }
    fn focus_in(&self) {}
    fn focus_out(&self) {}
    fn reset(&self) {}
    fn enable(&self) {}
    fn disable(&self) {}
    fn page_up(&self) {}
    fn page_down(&self) {}
    fn candidate_clicked(&self, _index: u32, _button: u32, _state: u32) {}
}

unsafe impl<T: IBusEngineImpl> IsSubclassable<T> for IBusEngine {
    fn class_init(class: &mut glib::Class<Self>) {
        Self::parent_class_init::<T>(class);
        let k = class.as_mut();
        k.process_key_event = Some(process_key_event::<T>);
        k.focus_in = Some(focus_in::<T>);
        k.focus_out = Some(focus_out::<T>);
        k.reset = Some(reset::<T>);
        k.enable = Some(enable::<T>);
        k.disable = Some(disable::<T>);
        k.page_up = Some(page_up::<T>);
        k.page_down = Some(page_down::<T>);
        k.candidate_clicked = Some(candidate_clicked::<T>);
    }
}

/// Callbacks receive a C object pointer; the subclass instance starts with it, so it can be cast directly to `T::Instance` to get `imp()`.
unsafe fn imp<'a, T: IBusEngineImpl>(ptr: *mut ffi::IBusEngine) -> &'a T {
    let instance = &*(ptr as *mut T::Instance);
    instance.imp()
}

unsafe extern "C" fn process_key_event<T: IBusEngineImpl>(p: *mut ffi::IBusEngine, keyval: c_uint, keycode: c_uint, state: c_uint) -> glib::ffi::gboolean {
    catch_unwind(AssertUnwindSafe(|| imp::<T>(p).process_key_event(keyval, keycode, state))).unwrap_or(false).into_glib()
}
unsafe extern "C" fn focus_in<T: IBusEngineImpl>(p: *mut ffi::IBusEngine) {
    let _ = catch_unwind(AssertUnwindSafe(|| imp::<T>(p).focus_in()));
}
unsafe extern "C" fn focus_out<T: IBusEngineImpl>(p: *mut ffi::IBusEngine) {
    let _ = catch_unwind(AssertUnwindSafe(|| imp::<T>(p).focus_out()));
}
unsafe extern "C" fn reset<T: IBusEngineImpl>(p: *mut ffi::IBusEngine) {
    let _ = catch_unwind(AssertUnwindSafe(|| imp::<T>(p).reset()));
}
unsafe extern "C" fn enable<T: IBusEngineImpl>(p: *mut ffi::IBusEngine) {
    let _ = catch_unwind(AssertUnwindSafe(|| imp::<T>(p).enable()));
}
unsafe extern "C" fn disable<T: IBusEngineImpl>(p: *mut ffi::IBusEngine) {
    let _ = catch_unwind(AssertUnwindSafe(|| imp::<T>(p).disable()));
}
unsafe extern "C" fn page_up<T: IBusEngineImpl>(p: *mut ffi::IBusEngine) {
    let _ = catch_unwind(AssertUnwindSafe(|| imp::<T>(p).page_up()));
}
unsafe extern "C" fn page_down<T: IBusEngineImpl>(p: *mut ffi::IBusEngine) {
    let _ = catch_unwind(AssertUnwindSafe(|| imp::<T>(p).page_down()));
}
unsafe extern "C" fn candidate_clicked<T: IBusEngineImpl>(p: *mut ffi::IBusEngine, index: c_uint, button: c_uint, state: c_uint) {
    let _ = catch_unwind(AssertUnwindSafe(|| imp::<T>(p).candidate_clicked(index, button, state)));
}

/// A NUL in the text cannot be represented in a C string, so it is stripped (recognized text and pinyin should not contain one; this is defensive and must not panic).
fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// Creates a new `IBusText` (a floating reference; once handed to libibus functions, they take ownership).
unsafe fn new_text(text: &str) -> *mut ffi::IBusText {
    ffi::ibus_text_new_from_string(c_string(text).as_ptr())
}

/// What the engine sends to the input context. `IBusText` and `IBusLookupTable` are floating-reference objects:
/// After being passed to `ibus_engine_*`, libibus takes them over and frees them, so nothing is freed here.
impl IBusEngine {
    fn raw(&self) -> *mut ffi::IBusEngine {
        self.to_glib_none().0
    }

    pub fn commit_text(&self, text: &str) {
        // SAFETY: called on the main thread; the text object is handed to libibus.
        unsafe { ffi::ibus_engine_commit_text(self.raw(), new_text(text)) }
    }

    /// Preedit, the whole run with a single underline. `cursor` is a character index (not a byte index).
    pub fn update_preedit(&self, text: &str, cursor: u32) {
        unsafe {
            let t = new_text(text);
            ffi::ibus_text_append_attribute(t, ffi::IBUS_ATTR_TYPE_UNDERLINE, ffi::IBUS_ATTR_UNDERLINE_SINGLE, 0, text.chars().count() as u32);
            ffi::ibus_engine_update_preedit_text(self.raw(), t, cursor, true.into_glib());
        }
    }

    pub fn hide_preedit(&self) {
        unsafe { ffi::ibus_engine_hide_preedit_text(self.raw()) }
    }

    /// The candidate table holds only this page (paging and highlight are decided by the Gateway); `highlight` is the index within the page. The table is hidden when the page is empty.
    pub fn update_lookup(&self, page: &[String], highlight: u32) {
        if page.is_empty() {
            self.hide_lookup();
            return;
        }
        let size = page.len() as u32;
        unsafe {
            let table = ffi::ibus_lookup_table_new(size, 0, true.into_glib(), false.into_glib());
            for text in page {
                ffi::ibus_lookup_table_append_candidate(table, new_text(text));
            }
            ffi::ibus_lookup_table_set_cursor_pos(table, highlight.min(size - 1));
            ffi::ibus_engine_update_lookup_table(self.raw(), table, true.into_glib());
        }
    }

    pub fn hide_lookup(&self) {
        unsafe { ffi::ibus_engine_hide_lookup_table(self.raw()) }
    }
}

/// Small helper for C strings, used when registering the component.
pub fn cstr(s: &str) -> CString {
    CString::new(s).expect("no NUL in a literal")
}
