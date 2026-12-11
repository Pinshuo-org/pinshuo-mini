// 拼音插件 pinshuo-mini:fcitx5 的 InputMethodEngineV2(Category=InputMethod 的插件必须是它,否则 fcitx5 5.1.23 在 listInputMethods 上段错误)。
#include <fcitx/addonfactory.h>
#include <fcitx/inputmethodengine.h>
#include "shell.h"

namespace pinshuo_mini {
class PinyinAddon final : public fcitx::InputMethodEngineV2 {
public:
    PinyinAddon(fcitx::Instance *i, PinshuoMini *mini) : shell_(i, mini), factory_([this](fcitx::InputContext &ic) { return new Ic(shell_, &ic); }) {
        i->inputContextManager().registerProperty("pinshuo-mini-pinyin", &factory_);
        FCITX_INFO() << "pinshuo-mini: loaded";
        char caps[512] = {};
        if (pinshuo_mini_capabilities(mini, caps, sizeof caps)) FCITX_INFO() << "pinshuo-mini: gateway capabilities " << caps;
        else FCITX_WARN() << "pinshuo-mini: gateway capabilities unknown: " << caps; // 能力未知不是加载失败
    }

    // 键事件交给核心:抬起、带 Shift/Ctrl/Alt/Super 的键由它判断(看 rawKey 的修饰键:key() 已归一化,去掉了字母上的 Shift)。
    void keyEvent(const fcitx::InputMethodEntry &, fcitx::KeyEvent &e) override {
        if (pinshuo_ic_key(pinyin(e.inputContext()), e.key().sym(), e.rawKey().states(), e.isRelease())) e.filterAndAccept();
    }
    // 焦点离开和切换输入法:组合中先 PinyinReset,再 CloseSession。下一次输入时重新打开会话。
    void deactivate(const fcitx::InputMethodEntry &, fcitx::InputContextEvent &e) override { pinshuo_ic_release(pinyin(e.inputContext())); }
    // 应用重置了输入框。
    void reset(const fcitx::InputMethodEntry &, fcitx::InputContextEvent &e) override { pinshuo_ic_reset(pinyin(e.inputContext())); }

private:
    PinshuoIc *pinyin(fcitx::InputContext *ic) { return ic->propertyFor(&factory_)->pinyin; }

    Shell shell_; // 最先构造、最后销毁
    fcitx::FactoryFor<Ic> factory_;
};
class PinyinFactory : public fcitx::AddonFactory {
    fcitx::AddonInstance *create(fcitx::AddonManager *m) override { return load<PinyinAddon>(m, "pinshuo-mini"); }
};

} // namespace pinshuo_mini
FCITX_ADDON_FACTORY(pinshuo_mini::PinyinFactory)
