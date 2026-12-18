//! libibus FFI: contains only the types, constants and functions this engine uses. **Hand-written**, no bindgen.
//!
//! No ibus `-sys` crate is available, and `IBusEngine` has to be subclassed from Rust, so the struct layouts must match the headers in `/usr/include/ibus-1.0` byte for byte.
//! Three layers of protection:
//! 1. Runtime: [`verify_layout`] queries the GObject type system for the instance and class sizes of `IBusEngine` at engine startup and compares them with the `size_of` values here; on a mismatch, startup is refused.
//! 2. Tests: the `tests` at the end compare the struct sizes and the slot offsets in use with the numbers in [`measured`]. The numbers come from the reference implementation for ibus 1.5.35. This repository has not re-measured them with `offsetof`, so at runtime `verify_layout()` checks them
//!    (`offsetof`/`sizeof`); see the README section "Re-measure after upgrading ibus".
//! 3. End to end: `tests/run-in-container.sh` runs scenarios with a real `ibus-daemon` and a real engine process, so every FFI function in use is exercised.
//!
//! Function prototypes (argument counts and types) cannot be checked at runtime; layer 3 covers them, and they were checked one by one against the headers.
//! Unlike the full version, this omits the property panel (`IBusPropList`) and the voice and handwriting parts: Pinshuo mini has no settings button and no voice.

#![allow(non_camel_case_types, non_snake_case, dead_code)]

use glib::ffi::{gboolean, gpointer, GArray, GType};
use glib::gobject_ffi::{GInitiallyUnowned, GInitiallyUnownedClass};
use std::ffi::{c_char, c_double, c_int, c_uint, c_void};

// ---------------------------------------------------------------------------
// Structs (layout checked against ibusobject.h, ibusservice.h, ibusengine.h)
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct IBusObject {
    pub parent: GInitiallyUnowned,
    pub flags: u32,
    pub priv_: gpointer,
}

#[repr(C)]
pub struct IBusObjectClass {
    pub parent: GInitiallyUnownedClass,
    pub destroy: Option<unsafe extern "C" fn(*mut IBusObject)>,
    pub pdummy: [gpointer; 7],
}

#[repr(C)]
pub struct IBusService {
    pub parent: IBusObject,
    pub priv_: gpointer,
}

#[repr(C)]
pub struct IBusServiceClass {
    pub parent: IBusObjectClass,
    pub service_method_call: Option<unsafe extern "C" fn()>,
    pub service_get_property: Option<unsafe extern "C" fn()>,
    pub service_set_property: Option<unsafe extern "C" fn()>,
    pub interfaces: *mut GArray,
    pub pdummy: [gpointer; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct IBusRectangle {
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
}

#[repr(C)]
pub struct IBusEngine {
    pub parent: IBusService,
    pub priv_: gpointer,
    pub enabled: gboolean,
    pub has_focus: gboolean,
    pub cursor_area: IBusRectangle,
    pub client_capabilities: c_uint,
}

#[repr(C)]
pub struct IBusEngineClass {
    pub parent: IBusServiceClass,
    pub process_key_event: Option<unsafe extern "C" fn(*mut IBusEngine, c_uint, c_uint, c_uint) -> gboolean>,
    pub focus_in: Option<unsafe extern "C" fn(*mut IBusEngine)>,
    pub focus_out: Option<unsafe extern "C" fn(*mut IBusEngine)>,
    pub reset: Option<unsafe extern "C" fn(*mut IBusEngine)>,
    pub enable: Option<unsafe extern "C" fn(*mut IBusEngine)>,
    pub disable: Option<unsafe extern "C" fn(*mut IBusEngine)>,
    pub set_cursor_location: Option<unsafe extern "C" fn(*mut IBusEngine, c_int, c_int, c_int, c_int)>,
    pub set_capabilities: Option<unsafe extern "C" fn(*mut IBusEngine, c_uint)>,
    pub page_up: Option<unsafe extern "C" fn(*mut IBusEngine)>,
    pub page_down: Option<unsafe extern "C" fn(*mut IBusEngine)>,
    pub cursor_up: Option<unsafe extern "C" fn(*mut IBusEngine)>,
    pub cursor_down: Option<unsafe extern "C" fn(*mut IBusEngine)>,
    pub property_activate: Option<unsafe extern "C" fn(*mut IBusEngine, *const c_char, c_uint)>,
    pub property_show: Option<unsafe extern "C" fn(*mut IBusEngine, *const c_char)>,
    pub property_hide: Option<unsafe extern "C" fn(*mut IBusEngine, *const c_char)>,
    pub candidate_clicked: Option<unsafe extern "C" fn(*mut IBusEngine, c_uint, c_uint, c_uint)>,
    pub set_surrounding_text: Option<unsafe extern "C" fn(*mut IBusEngine, *mut IBusText, c_uint, c_uint)>,
    pub process_hand_writing_event: Option<unsafe extern "C" fn(*mut IBusEngine, *const c_double, c_uint)>,
    pub cancel_hand_writing: Option<unsafe extern "C" fn(*mut IBusEngine, c_uint)>,
    pub set_content_type: Option<unsafe extern "C" fn(*mut IBusEngine, c_uint, c_uint)>,
    pub focus_in_id: Option<unsafe extern "C" fn(*mut IBusEngine, *const c_char, *const c_char)>,
    pub focus_out_id: Option<unsafe extern "C" fn(*mut IBusEngine, *const c_char)>,
    pub pdummy: [gpointer; 2],
}

// Types used only through pointers.
pub enum IBusText {}
pub enum IBusLookupTable {}
pub enum IBusBus {}
pub enum IBusFactory {}
pub enum IBusComponent {}
pub enum IBusEngineDesc {}

// ---------------------------------------------------------------------------
// Constants (ibustypes.h, ibusattributes.h, ibuskeysyms.h)
// ---------------------------------------------------------------------------

pub const IBUS_SHIFT_MASK: u32 = 1 << 0;
pub const IBUS_LOCK_MASK: u32 = 1 << 1;
pub const IBUS_CONTROL_MASK: u32 = 1 << 2;
pub const IBUS_MOD1_MASK: u32 = 1 << 3;
pub const IBUS_SUPER_MASK: u32 = 1 << 26;
pub const IBUS_HYPER_MASK: u32 = 1 << 27;
pub const IBUS_META_MASK: u32 = 1 << 28;
pub const IBUS_RELEASE_MASK: u32 = 1 << 30;

pub const IBUS_CAP_PREEDIT_TEXT: u32 = 1 << 0;
pub const IBUS_CAP_LOOKUP_TABLE: u32 = 1 << 2;
pub const IBUS_CAP_FOCUS: u32 = 1 << 3;

pub const IBUS_ATTR_TYPE_UNDERLINE: c_uint = 1;
pub const IBUS_ATTR_UNDERLINE_SINGLE: c_uint = 1;

// ---------------------------------------------------------------------------
// Functions (used on the engine side and for component registration)
// ---------------------------------------------------------------------------

#[link(name = "ibus-1.0")]
extern "C" {
    pub fn ibus_engine_get_type() -> GType;
    pub fn ibus_init();
    pub fn ibus_bus_new() -> *mut IBusBus;
    pub fn ibus_bus_is_connected(bus: *mut IBusBus) -> gboolean;
    pub fn ibus_bus_get_connection(bus: *mut IBusBus) -> *mut c_void;
    pub fn ibus_bus_request_name(bus: *mut IBusBus, name: *const c_char, flags: c_uint) -> c_uint;
    pub fn ibus_bus_register_component(bus: *mut IBusBus, component: *mut IBusComponent) -> gboolean;
    pub fn ibus_factory_new(connection: *mut c_void) -> *mut IBusFactory;
    pub fn ibus_factory_add_engine(factory: *mut IBusFactory, name: *const c_char, engine_type: GType);
    pub fn ibus_component_new(
        name: *const c_char,
        description: *const c_char,
        version: *const c_char,
        license: *const c_char,
        author: *const c_char,
        homepage: *const c_char,
        command_line: *const c_char,
        textdomain: *const c_char,
    ) -> *mut IBusComponent;
    pub fn ibus_component_add_engine(component: *mut IBusComponent, engine: *mut IBusEngineDesc);
    pub fn ibus_engine_desc_new(
        name: *const c_char,
        longname: *const c_char,
        description: *const c_char,
        language: *const c_char,
        license: *const c_char,
        author: *const c_char,
        icon: *const c_char,
        layout: *const c_char,
    ) -> *mut IBusEngineDesc;

    pub fn ibus_text_new_from_string(text: *const c_char) -> *mut IBusText;
    pub fn ibus_text_append_attribute(text: *mut IBusText, type_: c_uint, value: c_uint, start_index: c_uint, end_index: c_uint);

    pub fn ibus_engine_commit_text(engine: *mut IBusEngine, text: *mut IBusText);
    pub fn ibus_engine_update_preedit_text(engine: *mut IBusEngine, text: *mut IBusText, cursor_pos: c_uint, visible: gboolean);
    pub fn ibus_engine_hide_preedit_text(engine: *mut IBusEngine);
    pub fn ibus_engine_update_lookup_table(engine: *mut IBusEngine, table: *mut IBusLookupTable, visible: gboolean);
    pub fn ibus_engine_hide_lookup_table(engine: *mut IBusEngine);

    pub fn ibus_lookup_table_new(page_size: c_uint, cursor_pos: c_uint, cursor_visible: gboolean, round: gboolean) -> *mut IBusLookupTable;
    pub fn ibus_lookup_table_append_candidate(table: *mut IBusLookupTable, text: *mut IBusText);
    pub fn ibus_lookup_table_set_cursor_pos(table: *mut IBusLookupTable, cursor_pos: c_uint);
}

// ---------------------------------------------------------------------------
// Runtime check
// ---------------------------------------------------------------------------

/// Queries the GObject type system for the real `IBusEngine` instance and class sizes and compares them with the hand-written structs here.
/// A mismatch means the local libibus and this FFI are not the same layout version: continuing would write virtual functions into the wrong slots, so startup is refused.
pub fn verify_layout() -> Result<(), String> {
    use glib::gobject_ffi::{g_type_query, GTypeQuery};
    let mut query = GTypeQuery { type_: 0, type_name: std::ptr::null(), class_size: 0, instance_size: 0 };
    // SAFETY: ibus_engine_get_type returns a registered type; g_type_query only writes into query.
    unsafe { g_type_query(ibus_engine_get_type(), &mut query) };
    check_sizes(query.instance_size as usize, query.class_size as usize)
}

/// Pure function, for tests: given the real instance and class sizes, compares them with the hand-written structs.
pub fn check_sizes(instance_size: usize, class_size: usize) -> Result<(), String> {
    let (want_instance, want_class) = (std::mem::size_of::<IBusEngine>(), std::mem::size_of::<IBusEngineClass>());
    if instance_size != want_instance || class_size != want_class {
        return Err(format!(
            "libibus IBusEngine layout does not match this program's FFI: instance {instance_size} bytes (FFI expects {want_instance}),\
             class {class_size} bytes (FFI expects {want_class}). Re-measure as described in the README under \"Re-measure after upgrading ibus\" and update src/ffi.rs"
        ));
    }
    Ok(())
}

/// Numbers taken from the reference implementation, for ibus 1.5.35 (x86_64 Linux). This repository has not re-measured them with `offsetof`; the engine's `verify_layout()` checks the runtime layout when it starts in the container. Re-check after upgrading ibus.
pub mod measured {
    pub const IBUS_VERSION: &str = "1.5.35";
    pub const SIZEOF_IBUS_OBJECT: usize = 40;
    pub const SIZEOF_IBUS_OBJECT_CLASS: usize = 200;
    pub const SIZEOF_IBUS_SERVICE: usize = 48;
    pub const SIZEOF_IBUS_SERVICE_CLASS: usize = 264;
    pub const SIZEOF_IBUS_ENGINE: usize = 88;
    pub const SIZEOF_IBUS_ENGINE_CLASS: usize = 456;
    pub const SIZEOF_IBUS_RECTANGLE: usize = 16;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn struct_sizes_match_the_measured_values() {
        assert_eq!(size_of::<IBusObject>(), measured::SIZEOF_IBUS_OBJECT);
        assert_eq!(size_of::<IBusObjectClass>(), measured::SIZEOF_IBUS_OBJECT_CLASS);
        assert_eq!(size_of::<IBusService>(), measured::SIZEOF_IBUS_SERVICE);
        assert_eq!(size_of::<IBusServiceClass>(), measured::SIZEOF_IBUS_SERVICE_CLASS);
        assert_eq!(size_of::<IBusEngine>(), measured::SIZEOF_IBUS_ENGINE);
        assert_eq!(size_of::<IBusEngineClass>(), measured::SIZEOF_IBUS_ENGINE_CLASS);
        assert_eq!(size_of::<IBusRectangle>(), measured::SIZEOF_IBUS_RECTANGLE);
    }

    /// Virtual function slots used by the engine (the engine process fills them into the class struct).
    #[test]
    fn the_slots_the_engine_fills_are_where_the_header_puts_them() {
        assert_eq!(offset_of!(IBusEngine, cursor_area), 64);
        assert_eq!(offset_of!(IBusEngineClass, process_key_event), 264);
        assert_eq!(offset_of!(IBusEngineClass, focus_in), 272);
        assert_eq!(offset_of!(IBusEngineClass, focus_out), 280);
        assert_eq!(offset_of!(IBusEngineClass, reset), 288);
        assert_eq!(offset_of!(IBusEngineClass, enable), 296);
        assert_eq!(offset_of!(IBusEngineClass, disable), 304);
        assert_eq!(offset_of!(IBusEngineClass, page_up), 328);
        assert_eq!(offset_of!(IBusEngineClass, page_down), 336);
        assert_eq!(offset_of!(IBusEngineClass, candidate_clicked), 384);
    }

    #[test]
    fn check_sizes_accepts_the_measured_layout_and_refuses_any_other() {
        let ok = check_sizes(size_of::<IBusEngine>(), size_of::<IBusEngineClass>());
        assert!(ok.is_ok(), "{ok:?}");
        let bad = check_sizes(size_of::<IBusEngine>() + 8, size_of::<IBusEngineClass>()).unwrap_err();
        assert!(bad.contains("layout does not match this program's FFI"), "{bad}");
        assert!(check_sizes(size_of::<IBusEngine>(), size_of::<IBusEngineClass>() + 8).is_err());
    }
}
