// fcitx5 壳:把 Rust 核心(core/,头文件 pinshuo_mini_fcitx5.h)的回调翻成 fcitx5 的调用。只翻译,没有业务逻辑。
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

// 核心按这些位判断修饰键(core/src/keys.rs),必须与 fcitx5 的一致。CapsLock 和 NumLock 不阻止拼音,所以不在这里。
static_assert(uint32_t(fcitx::KeyState::Shift) == 1u << 0 && uint32_t(fcitx::KeyState::Ctrl) == 1u << 2 && uint32_t(fcitx::KeyState::Alt) == 1u << 3 &&
              uint32_t(fcitx::KeyState::Hyper) == 1u << 5 && uint32_t(fcitx::KeyState::Super) == 1u << 6 &&
              uint32_t(fcitx::KeyState::Super2) == 1u << 26 && uint32_t(fcitx::KeyState::Hyper2) == 1u << 27 && uint32_t(fcitx::KeyState::Meta) == 1u << 28);

namespace pinshuo_mini {
struct Shell;
// 每个输入上下文一份:核心里对应的拼音句柄,也是回调的 ic 参数。销毁时核心放手会话(组合还在就先 PinyinReset)。
struct Ic : fcitx::InputContextProperty {
    Ic(Shell &s, fcitx::InputContext *c);
    ~Ic() override;
    Shell &shell;
    fcitx::InputContext *ic;
    PinshuoIc *pinyin = nullptr;
};

// 插件在壳里的共同部分。成员按声明顺序销毁的反序:插件的输入上下文(factory)在它之前销毁,所以析构时核心里已没有上下文。
struct Shell {
    Shell(fcitx::Instance *i, PinshuoMini *m) : instance(i), mini(m) { dispatcher.attach(&i->eventLoop()); }
    ~Shell() {
        pinshuo_mini_close(mini); // 之后核心不再调用壳(含后台线程里的投递);等在途的投递返回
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

// 读 Gateway 地址(核心读:环境变量、配置文件、默认 socket),缺失或无效时拒绝加载;否则创建插件 A。
template <class A> fcitx::AddonInstance *load(fcitx::AddonManager *m, const char *tag) {
    char err[256] = {};
    PinshuoMini *mini = pinshuo_mini_new(&Shell::hostOps, err, sizeof err);
    if (!mini) { FCITX_ERROR() << tag << ": not loaded: " << err; return nullptr; }
    return new A(m->instance(), mini);
}

} // namespace pinshuo_mini
