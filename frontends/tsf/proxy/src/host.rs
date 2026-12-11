//! 前端核心的 `PinyinHost` 在代理里的实现:不画任何东西,只把核心的"重画"和"上屏"收集起来,
//! 请求处理完后由 `Connection` 按顺序编成 `Render`、`Commit` 帧发给 DLL(DLL 在应用的输入框里画预编辑和候选窗)。
//!
//! 核心保证先 `commit`、后 `render`,这里保持收集的顺序。日志只写核心给的方法名、状态码和状态变化;
//! 预编辑、候选、上屏文字只存在于收集的帧里,不进日志。

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use pinshuo_frontend_core::host::{MainPoster, PinyinHost, TimerHandle, UiHost};
use pinshuo_frontend_core::PinyinView;
use pinshuo_mini_tsf_ipc::RenderState;

use crate::log;

/// 一个请求处理期间产生的效果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Render(RenderState),
    Commit(String),
}

pub struct EffectHost {
    effects: RefCell<Vec<Effect>>,
    poster: MainPoster,
}

impl EffectHost {
    /// `poster` 把闭包交到代理的主循环线程(核心的同步控制器不用它,给将来的后台任务留着)。
    pub fn new(poster: MainPoster) -> Self {
        EffectHost { effects: RefCell::new(Vec::new()), poster }
    }

    /// 取走收集的效果。
    pub fn take(&self) -> Vec<Effect> {
        std::mem::take(&mut *self.effects.borrow_mut())
    }
}

/// 核心的画面状态 → 线协议的画面状态。
pub fn render_state(view: &PinyinView) -> RenderState {
    if !view.composing {
        return RenderState::default();
    }
    RenderState {
        composing: true,
        preedit: view.preedit.clone(),
        cursor: view.cursor,
        highlight: view.page.highlight_in_page,
        candidates: view.page.texts.clone(),
    }
}

impl UiHost for EffectHost {
    /// 核心的同步控制器不调用定时器。代理没有定时需求,所以不实现:回调被丢弃,并记一行日志,免得悄悄不触发。
    fn start_timer(&self, _delay: Duration, _f: Box<dyn FnOnce()>) -> TimerHandle {
        log::warn("timers are not supported by the proxy host; callback dropped");
        TimerHandle::inert()
    }

    fn main_thread_poster(&self) -> MainPoster {
        Arc::clone(&self.poster)
    }

    fn log_info(&self, message: &str) {
        log::info(message);
    }

    fn log_warn(&self, message: &str) {
        log::warn(message);
    }
}

impl PinyinHost for EffectHost {
    fn render(&self, view: &PinyinView) {
        self.effects.borrow_mut().push(Effect::Render(render_state(view)));
    }

    fn commit(&self, text: &str) {
        self.effects.borrow_mut().push(Effect::Commit(text.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinshuo_frontend_core::CandidatePageView;

    #[test]
    fn a_composing_view_carries_preedit_highlight_and_the_current_page() {
        let view = PinyinView {
            composing: true,
            preedit: "ni".into(),
            cursor: 2,
            page: CandidatePageView { texts: vec!["你".into(), "尼".into()], highlight_in_page: 1, ..Default::default() },
        };
        let state = render_state(&view);
        assert_eq!(state, RenderState { composing: true, preedit: "ni".into(), cursor: 2, highlight: 1, candidates: vec!["你".into(), "尼".into()] });
    }

    #[test]
    fn a_view_that_is_not_composing_clears_everything() {
        let view = PinyinView { composing: false, preedit: "stale".into(), ..Default::default() };
        assert_eq!(render_state(&view), RenderState::default());
    }

    #[test]
    fn effects_keep_their_order_and_are_taken_once() {
        let host = EffectHost::new(Arc::new(|_| {}));
        host.commit("你");
        host.render(&PinyinView::default());
        assert_eq!(host.take(), vec![Effect::Commit("你".into()), Effect::Render(RenderState::default())]);
        assert!(host.take().is_empty());
    }
}
