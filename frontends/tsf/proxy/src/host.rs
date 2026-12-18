//! The proxy's implementation of the frontend core's `PinyinHost`: it draws nothing; it only collects the core's "redraw" and "commit" calls,
//! and once the request is handled, `Connection` turns them, in order, into `Render` and `Commit` frames sent to the DLL (the DLL draws the preedit and candidate window in the application's input box).
//!
//! The core guarantees `commit` before `render`; this keeps the collected order. The log only records the method names, status codes and state changes that the core gives;
//! preedit, candidate and committed text exist only in the collected frames, never in the log.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use pinshuo_frontend_core::host::{MainPoster, PinyinHost, TimerHandle, UiHost};
use pinshuo_frontend_core::PinyinView;
use pinshuo_mini_tsf_ipc::RenderState;

use crate::log;

/// Effects produced while handling one request.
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
    /// `poster` hands a closure to the proxy's main loop thread (the core's synchronous controller does not use it; it is kept for future background tasks).
    pub fn new(poster: MainPoster) -> Self {
        EffectHost { effects: RefCell::new(Vec::new()), poster }
    }

    /// Takes the collected effects.
    pub fn take(&self) -> Vec<Effect> {
        std::mem::take(&mut *self.effects.borrow_mut())
    }
}

/// The core's render state → the wire protocol's render state.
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
    /// The core's synchronous controller never calls timers. The proxy has no timer needs, so it is not implemented: the callback is dropped and one log line is written, so that it does not silently never fire.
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
