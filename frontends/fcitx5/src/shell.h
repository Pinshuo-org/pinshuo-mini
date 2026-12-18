// fcitx5 shell: translates the callbacks of the Rust core (core/, header pinshuo_mini_fcitx5.h) into fcitx5 calls. Translation only, no business logic.
#pragma once
#include <memory>
#include <fcitx-utils/event.h>
#include <fcitx-utils/eventdispatcher.h>
#include <fcitx-utils/log.h>
#include <fcitx-utils/misc.h>
#include <fcitx/addonmanager.h>
#include <fcitx/candidatelist.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputcontextproperty.h>
#include <fcitx/inputpanel.h>
#include <fcitx/instance.h>
#include "pinshuo_mini_fcitx5.h"

// The core checks modifiers with these bits (core/src/keys.rs); they must match fcitx5's. CapsLock and NumLock do not block pinyin, so they are not here.
static_assert(uint32_t(fcitx::KeyState::Shift) == 1u << 0 && uint32_t(fcitx::KeyState::Ctrl) == 1u << 2 && uint32_t(fcitx::KeyState::Alt) == 1u << 3 &&
              uint32_t(fcitx::KeyState::Hyper) == 1u << 5 && uint32_t(fcitx::KeyState::Super) == 1u << 6 &&
              uint32_t(fcitx::KeyState::Super2) == 1u << 26 && uint32_t(fcitx::KeyState::Hyper2) == 1u << 27 && uint32_t(fcitx::KeyState::Meta) == 1u << 28);

namespace pinshuo_mini {
struct Shell;
// One per input context: the matching pinyin handle in the core, which is also the ic argument of the callbacks. On destruction the core releases the session (if a composition is still open, PinyinReset it first).
struct Ic : fcitx::InputContextProperty {
    Ic(Shell &s, fcitx::InputContext *c);
    ~Ic() override;
    Shell &shell;
    fcitx::InputContext *ic;
    PinshuoIc *pinyin = nullptr;
};

// The plugin's shared part in the shell. Members are destroyed in reverse declaration order: the plugin's input context (factory) is destroyed before it, so by the time of destruction the core has no context left.
struct Shell {
    Shell(fcitx::Instance *i, PinshuoMini *m) : instance(i), mini(m) { dispatcher.attach(&i->eventLoop()); }
    ~Shell() {
        pinshuo_mini_close(mini); // afterwards the core no longer calls the shell (including deliveries from background threads); wait for in-flight deliveries to return
        dispatcher.detach();
        pinshuo_mini_free(mini);
    }
    fcitx::Instance *instance;
    PinshuoMini *mini;
    fcitx::EventDispatcher dispatcher;
    static const PinshuoHost hostOps;
};
inline Ic::Ic(Shell &s, fcitx::InputContext *c) : shell(s), ic(c) { pinyin = pinshuo_ic_new(s.mini, this); }
inline Ic::~Ic() { pinshuo_ic_free(pinyin); }

// Reads the Gateway address (the core reads it: environment variable, config file, default socket); if it is missing or invalid, refuse to load; otherwise create plugin A.
template <class A> fcitx::AddonInstance *load(fcitx::AddonManager *m, const char *tag) {
    char err[256] = {};
    PinshuoMini *mini = pinshuo_mini_new(&Shell::hostOps, err, sizeof err);
    if (!mini) { FCITX_ERROR() << tag << ": not loaded: " << err; return nullptr; }
    return new A(m->instance(), mini);
}

} // namespace pinshuo_mini
