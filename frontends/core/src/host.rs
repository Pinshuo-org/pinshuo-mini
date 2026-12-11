//! 适配层要提供给核心的东西:画预编辑和候选、上屏、定时器、回到主线程、日志。对应完整版的 `ui-host.h`。
//!
//! 核心不引用任何输入法框架的类型。适配层(IBus、fcitx5、TSF)实现这两个 trait,并把框架对象包在里面。
//!
//! 线程模型:控制器只在框架的主线程上使用,所以 trait 不要求 `Send`,用 `Rc` 和 `RefCell`。
//! 当前控制器是同步的(拼说mini 的协议没有事件流,每个按键一次往返),所以核心本身不调用定时器和回主线程;
//! 它们留给适配层自己用(例如将来的事件流或后台任务),不实现也能跑通全部功能的测试。

use std::sync::Arc;
use std::time::Duration;

use crate::types::PinyinView;

/// 定时器句柄:销毁即取消。
pub struct TimerHandle {
    cancel: Option<Box<dyn FnOnce()>>,
}

impl TimerHandle {
    /// `cancel` 在句柄销毁时调用一次(定时器已经触发过也会调用,适配层要容忍)。
    pub fn new(cancel: impl FnOnce() + 'static) -> Self {
        Self { cancel: Some(Box::new(cancel)) }
    }

    /// 什么也不取消的句柄(测试里用)。
    pub fn inert() -> Self {
        Self { cancel: None }
    }
}

impl Drop for TimerHandle {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

/// "把闭包交到主线程执行"的函数。可以从任意线程调用;输入上下文已经销毁时适配层可以丢弃闭包。
pub type MainPoster = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

/// 与框架无关的基础能力:定时器、回主线程、日志。
pub trait UiHost {
    /// 一次性定时器:`delay` 之后在主线程上调用 `f`。返回的句柄销毁时取消。
    fn start_timer(&self, delay: Duration, f: Box<dyn FnOnce()>) -> TimerHandle;
    /// 返回一个 [`MainPoster`]。在主线程上调用;框架里只能在主线程上取的对象在这里取。
    fn main_thread_poster(&self) -> MainPoster;
    /// 日志。核心只写方法名、状态码、错误码和状态变化,不写输入内容(拼音、预编辑、候选、上屏文字)。
    fn log_info(&self, message: &str);
    fn log_warn(&self, message: &str);
}

/// 拼音相关的适配层:在 [`UiHost`] 之上,负责画预编辑和候选,以及把文字上屏。
pub trait PinyinHost: UiHost {
    /// 状态变了,重画。`view.composing` 为假时,适配层清空预编辑和候选窗。
    fn render(&self, view: &PinyinView);
    /// 把文字上屏。含输入内容,适配层不得记日志。
    fn commit(&self, text: &str);
}
