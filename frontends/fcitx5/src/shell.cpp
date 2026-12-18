// The shell's callback table: core -> fcitx5.
#include "shell.h"

namespace pinshuo_mini {
namespace {
struct Candidate : fcitx::CandidateWord { // a candidate-window row that was clicked: handed to the core (same as pressing a digit key)
    Candidate(Ic *s, int row, const char *t) : CandidateWord(fcitx::Text(t)), s_(s), row_(row) {}
    void select(fcitx::InputContext *) const override { pinshuo_ic_pick(s_->pinyin, row_); }
    Ic *s_;
    int row_;
};

struct Poster { fcitx::EventDispatcher *dispatcher; fcitx::TrackableObjectReference<fcitx::InputContext> ic; };
using Timer = std::unique_ptr<fcitx::EventSourceTime>;
// Released exactly once after the task is handed to the shell; if it is dropped (input context gone, scheduler torn down), the shared_ptr deleter releases it.
std::shared_ptr<PinshuoTask> own(PinshuoTask *t) { return {t, pinshuo_task_free}; }
Ic *of(void *u) { return static_cast<Ic *>(u); }
void render(void *u, const PinshuoView *v) {
    fcitx::InputContext *ic = of(u)->ic;
    fcitx::InputPanel &panel = ic->inputPanel();
    panel.reset();
    if (v->show) {
        fcitx::Text pre(v->preedit, fcitx::TextFormatFlag::Underline);
        if (v->cursor >= 0) pre.setCursor(v->cursor);
        panel.setClientPreedit(pre);
        panel.setPreedit(pre);
        if (v->n_candidates) {
            auto list = std::make_unique<fcitx::CommonCandidateList>();
            list->setPageSize(v->n_candidates);
            fcitx::KeyList labels;
            for (int i = 0; i < v->n_labels; ++i) labels.push_back(fcitx::Key(static_cast<fcitx::KeySym>(FcitxKey_1 + i)));
            list->setSelectionKey(labels);
            for (uint32_t i = 0; i < v->n_candidates; ++i) list->append<Candidate>(of(u), int(i), v->candidates[i]);
            list->setCursorIndex(v->highlight);
            panel.setCandidateList(std::move(list));
        }
    }
    ic->updatePreedit();
    ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
}
void *startTimer(void *u, uint64_t us, PinshuoTask *t) {
    auto task = own(t);
    // Precision must be 1 microsecond: with 0, fcitx5 stretches an 80 ms timer to about 200 ms before it fires.
    return new Timer(of(u)->shell.instance->eventLoop().addTimeEvent(
        CLOCK_MONOTONIC, fcitx::now(CLOCK_MONOTONIC) + us, 1, [task](fcitx::EventSourceTime *, uint64_t) { pinshuo_task_run(task.get()); return false; }));
}
void *posterNew(void *u) { return new Poster{&of(u)->shell.dispatcher, of(u)->ic->watch()}; }
void posterPost(void *p, PinshuoTask *t) {
    auto task = own(t);
    auto *po = static_cast<Poster *>(p);
    po->dispatcher->scheduleWithContext(po->ic, [task] { pinshuo_task_run(task.get()); });
}

} // namespace
const PinshuoHost Shell::hostOps = {
    render,
    [](void *u, const char *text) { of(u)->ic->commitString(text); },
    startTimer,
    [](void *timer) { delete static_cast<Timer *>(timer); },
    posterNew,
    posterPost,
    [](void *p) { delete static_cast<Poster *>(p); },
    [](int level, const char *msg) { if (level == 0) FCITX_INFO() << msg; else if (level == 1) FCITX_WARN() << msg; else FCITX_ERROR() << msg; },
};

} // namespace pinshuo_mini
