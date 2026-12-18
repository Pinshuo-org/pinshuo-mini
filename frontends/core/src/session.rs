//! The session of one input context on the Gateway: opening, forgetting and closing the session ID. Corresponds to `gateway-session.*` in the full version (shared and speech parts removed).
//!
//! One session per input context, held by the controller. The session ID is assigned by the Gateway; the frontend only passes it back unchanged.
//! When the Gateway does not recognize this ID (`UNKNOWN_SESSION`, for example after a Gateway restart), [`Session::forget`] is called to drop it, and the next key reopens the session.
//!
//! Threading: used only on the framework's main thread (`RefCell`, not `Send`).

use std::cell::RefCell;
use std::rc::Rc;

use crate::client::Client;
use crate::types::CallFailure;

pub struct Session {
    client: Rc<Client>,
    /// `None` means there is no open session.
    id: RefCell<Option<String>>,
}

impl Session {
    pub fn new(client: Rc<Client>) -> Self {
        Self { client, id: RefCell::new(None) }
    }

    /// The current session ID; `None` when there is no session.
    pub fn id(&self) -> Option<String> {
        self.id.borrow().clone()
    }

    /// Opens one if there is no session yet, and returns the session ID. No request is sent when a session already exists.
    pub fn ensure_open(&self) -> Result<String, CallFailure> {
        if let Some(id) = self.id() {
            return Ok(id);
        }
        let id = self.client.open_session()?;
        *self.id.borrow_mut() = Some(id.clone());
        Ok(id)
    }

    /// Forgets the session ID only, without sending a request. The next [`Session::ensure_open`] reopens it.
    pub fn forget(&self) {
        self.id.borrow_mut().take();
    }

    /// Closes the session and forgets the ID. Does nothing when there is no session. Even if the close request fails, the local ID is cleared.
    pub fn close(&self) -> Result<(), CallFailure> {
        let Some(id) = self.id.borrow_mut().take() else {
            return Ok(());
        };
        self.client.close_session(&id)
    }
}
