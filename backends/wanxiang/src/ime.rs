//! Abstraction of the input method engine. The protocol layer ([`crate::engine`]) depends only on it, and does not know whether librime or a test stand-in is behind it.
//!
//! Conventions (consistent with librime's behavior):
//! - Sessions use opaque `u64` identifiers, allocated by [`Ime::create_session`].
//! - Selection ([`Ime::select`]) uses an index into the full table. A selected candidate may be committed immediately, or stay in the composition waiting for the rest:
//!   librime's partial selection is the latter (the pre-edit becomes "selected text plus remaining pinyin", and backspace can undo it); text is committed only by the last selection.
//!   The selected text is at the start of the pre-edit, with its length in [`ImeContext::sel_start`]; the protocol layer extracts it from there and commits it on the spot, per the protocol.
//! - Committed text is taken by [`Ime::take_commit`], and cleared once taken.

/// Composition state from one query. The text fields are all user input and must not be written to logs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImeContext {
    /// Pre-edit: pinyin, which after a partial selection also contains the selected text.
    pub preedit: String,
    /// Cursor position within the pre-edit, as a UTF-8 byte offset.
    pub cursor: u32,
    /// Number of bytes of text already selected at the start of the pre-edit (after a partial selection). 0 when there is no selected text.
    pub sel_start: u32,
    /// Page size of the scheme.
    pub page_size: u32,
    /// Whether the composition is non-empty.
    pub composing: bool,
    /// Full-table candidates (the count is capped).
    pub candidates: Vec<String>,
}

pub trait Ime: Send + Sync {
    /// Creates a new session. Returns `None` on failure.
    fn create_session(&self) -> Option<u64>;
    fn destroy_session(&self, id: u64);
    /// Handles one key press. Returns whether the engine handled it.
    fn process_key(&self, id: u64, keycode: u32, mask: u32) -> bool;
    /// Takes the committed text. `None` if there is none.
    fn take_commit(&self, id: u64) -> Option<String>;
    /// Current composition and candidates. Returns `None` if the session does not exist; when there is no composition, `composing` is false.
    fn context(&self, id: u64) -> Option<ImeContext>;
    /// Selects the `index`-th candidate in the full table. Returns `false` for an invalid index.
    fn select(&self, id: u64, index: usize) -> bool;
    /// Clears the composition without committing.
    fn clear(&self, id: u64);
}
