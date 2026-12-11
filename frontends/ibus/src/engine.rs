//! 引擎本身:`PinshuoMiniEngine`,`IBusEngine` 的 Rust 子类。
//!
//! `ibus-daemon` 为每个输入上下文起一个引擎对象。每个引擎对象持有一个 [`PinyinController`](自己的会话),
//! 控制器在第一次需要时才创建;所有引擎共用进程里的一个 [`Client`](一条到 Gateway 的连接)。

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

/// 启动时设一次。只在主线程上读(`Rc` 不是 `Send`)。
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
        /// 已有的控制器(不创建)。返回副本,调用期间不持有 `RefCell` 的借用:控制器的回调里可能再进入引擎。
        fn existing(&self) -> Option<Rc<PinyinController>> {
            self.controller.borrow().clone()
        }

        /// 第一次需要时创建。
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
        /// 按键的去向:只有不带修饰键的按下交给拼音控制器;抬起事件和带修饰键的键交还应用。
        fn process_key_event(&self, keyval: u32, _keycode: u32, state: u32) -> bool {
            if !is_pinyin_key_press(state) {
                return false;
            }
            self.controller().key(keyval)
        }

        /// 失去焦点:组合中先 `PinyinReset`,再关闭会话。下一次输入时重新打开。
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

        /// 应用重置了输入框(IBus 的 reset):清空组合。
        fn reset(&self) {
            if let Some(controller) = self.existing() {
                controller.reset_by_application();
            }
        }

        /// IBus 的候选表翻页按钮。与 PgUp、PgDn 键相同。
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

        /// 鼠标点中候选。`index` 是候选表里的下标,即页内下标。
        fn candidate_clicked(&self, index: u32, _button: u32, _state: u32) {
            if let Some(controller) = self.existing() {
                controller.pick_row(index);
            }
        }
    }
}
