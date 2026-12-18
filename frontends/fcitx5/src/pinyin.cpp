// Pinyin plugin pinshuo-mini: fcitx5's InputMethodEngineV2 (a plugin with Category=InputMethod must be this class, otherwise fcitx5 5.1.23 segfaults in listInputMethods).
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
        else FCITX_WARN() << "pinshuo-mini: gateway capabilities unknown: " << caps; // unknown capabilities are not a load failure
    }

    // Key events go to the core, which judges releases and keys with Shift/Ctrl/Alt/Super (it looks at the rawKey modifiers: key() is already normalized and has dropped Shift on letters).
    void keyEvent(const fcitx::InputMethodEntry &, fcitx::KeyEvent &e) override {
        if (pinshuo_ic_key(pinyin(e.inputContext()), e.key().sym(), e.rawKey().states(), e.isRelease())) e.filterAndAccept();
    }
    // Focus loss and input method switch: while composing, send PinyinReset first, then CloseSession. The session is reopened on the next input.
    void deactivate(const fcitx::InputMethodEntry &, fcitx::InputContextEvent &e) override { pinshuo_ic_release(pinyin(e.inputContext())); }
    // The application reset the input box.
    void reset(const fcitx::InputMethodEntry &, fcitx::InputContextEvent &e) override { pinshuo_ic_reset(pinyin(e.inputContext())); }

private:
    PinshuoIc *pinyin(fcitx::InputContext *ic) { return ic->propertyFor(&factory_)->pinyin; }

    Shell shell_; // constructed first, destroyed last
    fcitx::FactoryFor<Ic> factory_;
};
class PinyinFactory : public fcitx::AddonFactory {
    fcitx::AddonInstance *create(fcitx::AddonManager *m) override { return load<PinyinAddon>(m, "pinshuo-mini"); }
};

} // namespace pinshuo_mini
FCITX_ADDON_FACTORY(pinshuo_mini::PinyinFactory)
