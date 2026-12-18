//! The engine itself: `PinshuoMiniEngine`, a Rust subclass of `IBusEngine`.
//!
//! `ibus-daemon` starts one engine object per input context. Each engine object holds one [`PinyinController`] (its own session),
//! the controller is created only when first needed; all engines in the process share one [`Client`] (a connection to the Gateway).

use std::cell::RefCell;
use std::rc::Rc;

use glib::prelude::*;
use glib::subclass::prelude::*;
use pinshuo_frontend_core::{Client, PageDirection, PinyinController};

use crate::engine_base::{IBusEngine, IBusEngineImpl};
use crate::host::IbusHost;
use crate::keys::is_pinyin_key_press;

thread_local! {
    static CLIENT: RefCell<Option<Rc<Client>>> = const { RefCell::new(None) };
}

/// Set once at startup. Only read on the main thread (`Rc` is not `Send`).
pub fn configure(client: Rc<Client>) {
    CLIENT.with(|c| *c.borrow_mut() = Some(client));
}

fn client() -> Rc<Client> {
    CLIENT
        .with(|c| c.borrow().clone())
        .expect("engine::configure must run before the first engine is created")
}

glib::wrapper! {
    pub struct PinshuoMiniEngine(ObjectSubclass<imp::PinshuoMiniEngine>) @extends IBusEngine;
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct PinshuoMiniEngine {
        controller: RefCell<Option<Rc<PinyinController>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PinshuoMiniEngine {
        const NAME: &'static str = "PinshuoMiniEngine";
        type Type = super::PinshuoMiniEngine;
        type ParentType = IBusEngine;
    }

    impl ObjectImpl for PinshuoMiniEngine {}

    impl PinshuoMiniEngine {
        /// The existing controller (not created). Returns a copy and does not hold a `RefCell` borrow during the call, since the controller's callbacks may re-enter the engine.
        fn existing(&self) -> Option<Rc<PinyinController>> {
            self.controller.borrow().clone()
        }

        /// Created the first time it is needed.
        fn controller(&self) -> Rc<PinyinController> {
            if let Some(controller) = self.existing() {
                return controller;
            }
            let engine: IBusEngine = self.obj().clone().upcast();
            let controller = Rc::new(PinyinController::new(client(), Rc::new(IbusHost::new(&engine))));
            *self.controller.borrow_mut() = Some(controller.clone());
            controller
        }
    }

    impl IBusEngineImpl for PinshuoMiniEngine {
        /// Key routing: only unmodified key presses go to the pinyin controller; key releases and modified keys go back to the application.
        fn process_key_event(&self, keyval: u32, _keycode: u32, state: u32) -> bool {
            if !is_pinyin_key_press(state) {
                return false;
            }
            self.controller().key(keyval)
        }

        /// Focus lost: while composing, send `PinyinReset` first, then close the session. It is reopened on the next input.
        fn focus_out(&self) {
            if let Some(controller) = self.existing() {
                controller.release();
            }
        }

        fn disable(&self) {
            if let Some(controller) = self.existing() {
                controller.release();
            }
        }

        /// The application reset the input box (IBus reset): clear the composition.
        fn reset(&self) {
            if let Some(controller) = self.existing() {
                controller.reset_by_application();
            }
        }

        /// The IBus candidate table page buttons. Same as the PgUp and PgDn keys.
        fn page_up(&self) {
            if let Some(controller) = self.existing() {
                controller.page(PageDirection::Previous);
            }
        }

        fn page_down(&self) {
            if let Some(controller) = self.existing() {
                controller.page(PageDirection::Next);
            }
        }

        /// Mouse click on a candidate. `index` is the index in the candidate table, i.e. the index within the page.
        fn candidate_clicked(&self, index: u32, _button: u32, _state: u32) {
            if let Some(controller) = self.existing() {
                controller.pick_row(index);
            }
        }
    }
}
