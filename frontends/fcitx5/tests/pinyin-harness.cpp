// 拼音输入的壳集成测试:进程内 fcitx5 + 真的插件(C++ 壳)+ 真的 Rust 核心 + 假 Gateway 子进程(Rust 可执行文件)。
// 拼音状态机本身(按键分流、选词、超时、组合丢失……)在 frontends/core 的 Rust 测试里,核心的 C ABI 在 core/tests/abi.rs;
// 这里只测"壳把 fcitx5 的东西翻对了":按键有没有进核心、预编辑和候选窗有没有画到输入框、上屏、生命周期事件、回主线程。
// 假 Gateway 的拼音表:ni → 你尼妮泥倪 | 拟腻逆匿溺 | 昵呢(每页 5 个);hao → 好号浩豪毫。
//
// 用法:pinyin-harness <场景> <构建目录> [--installed]   每个场景一个进程。场景表见 kScenarios,run-in-container.sh 逐个运行。
#include "harness.h"

namespace {
using namespace pt;

enum class Mode { Fake, NoServer };

std::vector<std::string> page1() { return {"你", "尼", "妮", "泥", "倪"}; }
std::vector<std::string> page2() { return {"拟", "腻", "逆", "匿", "溺"}; }

// ---- 输入和显示 ----
std::vector<Step> composing() {
    return {{0, [](Ctx &c) {
        check(c.key("n"), "letter n is taken by the input method");
        check(c.pre() == "n", "the fcitx5 panel shows the Gateway's preedit: n");
        c.key("i");
        check(c.pre() == "ni" && c.cands() == page1(), "the panel shows preedit ni and the first page of candidates");
        check(c.highlight() == 0, "the candidate cursor is on the highlighted row");
        auto list = c.ic->inputPanel().candidateList();
        check(list && list->size() == 5, "five candidates are shown, one page");
        check(c.key("1"), "digit 1 is taken while composing");
        check(c.rec.commits == std::vector<std::string>{"你"}, "digit 1 commits the first candidate through the application's commit");
        check(c.pre().empty() && c.cands().empty(), "preedit and candidates are cleared after the commit");
        check(!c.key("1"), "a digit with no composition goes back to the application");
        const Snapshot g = c.gwsnap();
        check(g.count("OpenSession") == 1 && g.sessions == 1, "the Gateway saw one OpenSession " + g.describe());
        check(g.count("PinyinKey") == 2 && g.count("PinyinSelect") == 1, "two PinyinKey and one PinyinSelect reached the Gateway " + g.describe());
        check(g.keys == std::vector<std::string>{"4e", "49"}, "the keys were sent as virtual keys N and I " + g.describe());
    }}};
}

std::vector<Step> space() {
    return {{0, [](Ctx &c) {
        c.type({"n", "i"});
        check(c.key("space"), "space is taken while composing");
        check(c.rec.commits == std::vector<std::string>{"你"}, "space commits what the Gateway answers (the first candidate)");
        check(c.pre().empty() && c.cands().empty(), "the panel is cleared");
        check(!c.key("space"), "space with no composition goes back to the application");
    }}};
}

std::vector<Step> paging() {
    return {{0, [](Ctx &c) {
        c.type({"n", "i"});
        check(c.key("Page_Down"), "Page_Down is taken");
        check(c.pre() == "ni" && c.cands() == page2(), "Page_Down shows the Gateway's second page");
        check(c.key("Page_Up") && c.cands() == page1(), "Page_Up goes back to page 1");
        c.key("Page_Down");
        check(c.key("2"), "digit 2 is taken on page 2");
        check(c.rec.commits == std::vector<std::string>{"腻"}, "digit 2 commits the second candidate of page 2");
        const Snapshot g = c.gwsnap();
        check(g.count("PinyinPage") == 3 && g.count("PinyinSelect") == 1, "paging asks the Gateway (three PinyinPage) and the pick is one PinyinSelect");
    }}};
}

std::vector<Step> backspaceEscape() {
    return {{0, [](Ctx &c) {
        check(!c.key("BackSpace"), "BackSpace with no composition goes to the application");
        c.type({"n", "i"});
        check(c.key("BackSpace") && c.pre() == "n", "BackSpace is taken while composing and shortens the preedit");
        check(c.key("BackSpace") && c.pre().empty() && c.cands().empty(), "BackSpace on the last letter clears the panel");
        c.type({"n", "i"});
        check(c.key("Escape") && c.pre().empty() && c.cands().empty(), "Escape cancels the composition");
        check(c.rec.commits.empty(), "nothing was committed");
    }}};
}

std::vector<Step> modifiers() {
    return {{0, [](Ctx &c) {
        for (const char *chord : {"Control+n", "Shift+n", "Alt+n", "Super+n", "Control+Shift+n"})
            check(!c.key(chord), std::string(chord) + " goes to the application");
        check(!c.key("n", true), "a key release is not handled");
        const Snapshot idle = c.gwsnap();
        check(idle.count("OpenSession") == 0 && idle.count("PinyinKey") == 0, "none of them reached the Gateway (not even an OpenSession)");
        check(c.pre().empty(), "the panel stays empty");
        check(c.key("n"), "the plain letter is taken afterwards");
        check(!c.key("Control+n"), "Ctrl+n during a composition still goes to the application");
        check(!c.key("n", true), "the release of n during a composition goes to the application");
        check(c.pre() == "n" && c.gwsnap().count("PinyinKey") == 1, "the composition is untouched and nothing more was sent");
    }}};
}

std::vector<Step> unhandled() {
    return {{0, [](Ctx &c) {
        for (const char *k : {"1", "space", "Return", "Tab", "Escape", "F1"}) check(!c.key(k), std::string(k) + " with no composition goes to the application");
        check(c.gwsnap().count("PinyinKey") == 0, "no request was sent for them");
        c.key("n");
        check(!c.key("F1"), "F1 (no virtual key) during a composition goes to the application");
        check(!c.key("Tab") && c.pre() == "n", "Tab is asked of the Gateway, answered UNHANDLED: goes to the application, composition stays");
        const Snapshot g = c.gwsnap();
        check(g.keys == std::vector<std::string>{"4e", "9"}, "Tab did reach the Gateway (virtual key 0x9), F1 did not");
    }}};
}

std::vector<Step> click() {
    return {{0, [](Ctx &c) {
        c.type({"n", "i"});
        auto list = c.ic->inputPanel().candidateList();
        check(list && list->size() == 5, "five candidates are shown");
        if (!list) return;
        list->candidate(2).select(c.ic.get()); // 鼠标点中第 3 行
        check(c.rec.commits == std::vector<std::string>{"妮"}, "clicking row 2 commits that candidate");
        check(c.pre().empty() && c.cands().empty(), "the panel is cleared");
        check(c.gwsnap().count("PinyinSelect") == 1, "clicking sent one PinyinSelect");
    }}};
}

// ---- 生命周期 ----
std::vector<Step> focusOut() {
    return {{0, [](Ctx &c) {
        c.type({"n", "i"});
        c.ic->focusOut();
        check(c.pre().empty() && c.cands().empty(), "focus out clears the panel");
        const Snapshot g = c.gwsnap();
        check(g.count("PinyinReset") == 1 && g.count("CloseSession") == 1 && g.sessions == 0, "focus out sends PinyinReset and CloseSession; no session is left");
        c.ic->focusIn();
        check(c.key("n") && c.gwsnap().count("OpenSession") == 2, "typing after the focus returns opens a new session");
        check(c.rec.commits.empty(), "nothing was committed by leaving the focus");
    }}};
}

std::vector<Step> appReset() {
    return {{0, [](Ctx &c) {
        c.type({"n", "i"});
        c.ic->reset();
        check(c.pre().empty() && c.cands().empty(), "an application reset clears the panel");
        const Snapshot g = c.gwsnap();
        check(g.count("PinyinReset") == 1 && g.count("CloseSession") == 0 && g.sessions == 1, "it resets the composition and keeps the session");
        check(c.key("n") && c.gwsnap().count("OpenSession") == 1, "typing afterwards reuses the session");
    }}};
}

std::vector<Step> destroy() {
    return {{0, [](Ctx &c) {
                 c.type({"n", "i"});
                 c.ic.reset(); // 输入框销毁
                 const Snapshot g = c.gwsnap();
                 check(g.count("PinyinReset") == 1 && g.count("CloseSession") == 1 && g.sessions == 0, "destroying the input context resets, then closes the session");
             }},
            {300, [](Ctx &c) { check(c.gwsnap().count("CloseSession") == 1, "the event loop keeps running and nothing is closed twice"); }}};
}

std::vector<Step> switchIm() {
    return {{0, [](Ctx &c) {
        c.type({"n", "i"});
        c.instance->setCurrentInputMethod("pinshuo-mini-alt");
        check(c.pre().empty() && c.cands().empty(), "switching the input method clears the panel");
        const Snapshot g = c.gwsnap();
        check(g.count("PinyinReset") == 1 && g.count("CloseSession") == 1, "switching away resets, then closes the session");
        c.instance->setCurrentInputMethod("pinshuo-mini");
        check(c.key("n") && c.gwsnap().count("OpenSession") == 2, "switching back and typing opens a second session");
    }}};
}

std::vector<Step> twoContexts() {
    return {{0, [](Ctx &c) {
        c.type({"n", "i"});
        // 第二个输入框:各有各的会话和组合。
        Rec other;
        auto second = std::make_unique<Field>(c.instance->inputContextManager(), &other);
        second->focusIn();
        fcitx::KeyEvent h(second.get(), fcitx::Key("h"), false);
        second->keyEvent(h);
        check(h.filtered() && second->inputPanel().clientPreedit().toString() == "h", "a second input context composes on its own");
        check(c.pre() == "ni", "the first input context's composition is untouched");
        check(c.gwsnap().sessions == 2, "each input context has its own Gateway session");
        second.reset();
        check(c.gwsnap().sessions == 1 && c.pre() == "ni", "destroying the second closes only its session");
    }}};
}

// ---- 失败路径 ----
std::vector<Step> gatewayDown() {
    return {{0, [](Ctx &c) {
        const long long start = nowMs();
        const bool taken = c.key("n");
        const long long took = nowMs() - start;
        check(!taken && c.pre().empty(), "with no Gateway the key goes back to the application and nothing is shown");
        check(took < 1500, "the key returned within the call deadline (took " + std::to_string(took) + " ms)");
    }}};
}

std::vector<Step> gatewayRestart() {
    return {{0, [](Ctx &c) {
                 c.type({"n", "i"});
                 check(c.pre() == "ni", "composing with the Gateway up");
                 c.gw->stop();
                 const long long start = nowMs();
                 const bool taken = c.key("h");
                 const long long took = nowMs() - start;
                 check(!taken, "with the Gateway gone the key goes back to the application");
                 check(took < 1500, "the key returned within the call deadline (took " + std::to_string(took) + " ms)");
                 check(c.pre().empty() && c.cands().empty(), "the composition was dropped: the panel is cleared");
                 check(!c.key("n"), "while the Gateway is down letters keep going back to the application");
                 c.gw->restart();
             }},
            {1500, [](Ctx &c) { // 退避重连要一点时间
                 check(c.key("n"), "after the Gateway came back the first letter starts a composition again");
                 c.key("i");
                 check(c.pre() == "ni" && c.cands() == page1(), "and the composition works as before");
                 check(c.key("1") && c.rec.commits == std::vector<std::string>{"你"}, "it commits");
             }}};
}

// ---- 日志 ----
std::vector<Step> log() {
    return {{0, [](Ctx &c) {
        for (const char *letter : {"x", "v", "k", "w"}) c.key(letter); // xvkw:不像任何拼音,也不会出现在日志的普通文字里
        check(c.pre() == "xvkw", "the probe letters went through the panel");
        c.type({"Escape", "n", "i"});
        c.key("1");
        c.ic->focusOut();
        c.gw->stop();
        c.ic->focusIn();
        c.key("n"); // 失败也会写日志(只有方法名和状态码)
    }}};
}

// ---- 回主线程 ----
std::vector<Step> mainThread() {
    return {{0, [](Ctx &c) {
        c.type({"n", "i", "space"});
        c.ic->focusOut();
        check(!c.rec.threads.empty() && c.rec.threads.size() == 1 && *c.rec.threads.begin() == c.mainThread, "the panel and the commit were driven on the fcitx5 main thread only");
    }}};
}

struct Scenario {
    const char *name;
    std::vector<Step> (*steps)();
    Mode mode;
};

const std::vector<Scenario> kScenarios = {
    {"composing", composing, Mode::Fake},       {"space", space, Mode::Fake},
    {"paging", paging, Mode::Fake},             {"backspace-escape", backspaceEscape, Mode::Fake},
    {"modifiers", modifiers, Mode::Fake},       {"unhandled", unhandled, Mode::Fake},
    {"click", click, Mode::Fake},               {"focus-out", focusOut, Mode::Fake},
    {"app-reset", appReset, Mode::Fake},        {"destroy", destroy, Mode::Fake},
    {"switch-im", switchIm, Mode::Fake},        {"two-contexts", twoContexts, Mode::Fake},
    {"gateway-down", gatewayDown, Mode::NoServer}, {"gateway-restart", gatewayRestart, Mode::Fake},
    {"log", log, Mode::Fake},                   {"main-thread", mainThread, Mode::Fake},
};

} // namespace

int main(int argc, char **argv) {
    if (argc < 3) {
        std::cerr << "usage: pinyin-harness <scenario> <build-dir> [--installed]\n";
        return 2;
    }
    const Scenario *scenario = nullptr;
    for (const Scenario &s : kScenarios)
        if (std::string(argv[1]) == s.name) scenario = &s;
    if (!scenario) {
        std::cerr << "unknown scenario: " << argv[1] << "\n";
        return 2;
    }
    const bool installed = argc > 3 && std::string(argv[3]) == "--installed";
    Sandbox box(argv[2], installed);
    std::unique_ptr<Gateway> gateway;
    if (scenario->mode == Mode::Fake) {
        gateway = std::make_unique<Gateway>(box.dir);
        if (!gateway->ready()) {
            std::cout << "FAIL the fake Gateway did not start\n";
            return 1;
        }
        setenv("PINSHUO_MINI_GATEWAY", gateway->target().c_str(), 1);
    } else {
        setenv("PINSHUO_MINI_GATEWAY", ("unix:" + (box.dir / "nobody-listens.sock").string()).c_str(), 1);
    }

    Ctx ctx;
    ctx.gw = gateway.get();
    bool loaded = false;
    const std::string fcitxLog = runSteps(ctx, box.dir, scenario->steps(), [&](Ctx &c) { loaded = c.instance->addonManager().addon("pinshuo-mini", false) != nullptr; });

    check(loaded && has(fcitxLog, "pinshuo-mini: loaded"), "fcitx5 loaded the pinshuo-mini addon");
    check(!has(fcitxLog, "internal error"), "no panic was caught in the core");
    // 日志隐私:输入框显示过的每个候选文字和每个预编辑(任意长度)都不得作为完整字母串出现在日志里。
    bool leakedCandidate = false, leakedPinyin = false;
    for (const std::string &text : ctx.rec.shownCandidates) leakedCandidate = leakedCandidate || containsWord(fcitxLog, text);
    for (const std::string &text : ctx.rec.shownPreedits) leakedPinyin = leakedPinyin || containsWord(fcitxLog, text);
    check(!leakedCandidate, "the log holds no candidate text (every candidate shown, any length)");
    check(!leakedPinyin, "the log holds no pinyin letters of the preedit (every preedit shown, any length)");
    // 自检:匹配器找得到完整的词,忽略藏在别的词里的子串,否则上面两条要么空转要么误报。
    check(containsWord("pinshuo: preedit ni", "ni") && containsWord("x:n", "n") && !containsWord("Loaded addon unicode", "ni") && !containsWord("ning", "n"),
          "the log word matcher finds a whole word and ignores it inside another word");
    if (std::string(scenario->name) == "log") {
        check(ctx.rec.shownPreedits.count("xvkw") > 0 && ctx.rec.shownPreedits.count("ni") > 0, "the probe sequences xvkw and ni really were shown, so the log check is not idle");
        check(has(fcitxLog, "pinshuo: ") && has(fcitxLog, "failed with gRPC status"), "the failure left a log line from the core, naming the method and status (so the log check had something to check)");
    }
    if (failures > 0) std::cout << "--- fcitx5 log ---\n" << fcitxLog << "--- end ---\n";
    std::cout << "scenario " << scenario->name << (failures == 0 ? ": passed" : ": " + std::to_string(failures) + " failure(s)") << "\n";
    return failures == 0 ? 0 : 1;
}
