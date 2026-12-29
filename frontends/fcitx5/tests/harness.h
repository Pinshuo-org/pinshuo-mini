// Shared parts of the fcitx5 shell integration tests: in-process fcitx5 (real plugin, real Rust core), a recording fake input box, the fake Gateway subprocess,
// sandbox directories and environment, assertions. One process per scenario (one fcitx5 instance per process).
//
// The peer is the standalone Rust executable pinshuo-fcitx5-fake-gateway (see ../fake-gateway): it periodically writes the session count, the call count of each method, and
// the received virtual keys into its snapshot file. The assertions here look at only two things: the state the user sees in the input box (preedit, candidate window, commit, and whether a key was swallowed),
// and the fake Gateway snapshot. Exit code 0: all assertions passed; 1: an assertion failed (or the watchdog timed out); 2: usage error.
#pragma once

#include <fcitx-utils/event.h>
#include <fcitx-utils/eventdispatcher.h>
#include <fcitx-utils/key.h>
#include <fcitx/addonmanager.h>
#include <fcitx/candidatelist.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputmethodgroup.h>
#include <fcitx/inputmethodmanager.h>
#include <fcitx/inputpanel.h>
#include <fcitx/instance.h>

#include <fcntl.h>
#include <signal.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <unistd.h>

#include <chrono>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <functional>
#include <iostream>
#include <map>
#include <set>
#include <sstream>
#include <string>
#include <thread>
#include <vector>

namespace pt {
namespace fs = std::filesystem;

inline int failures = 0;
inline void check(bool ok, const std::string &what) {
    std::cout << (ok ? "PASS " : "FAIL ") << what << std::endl;
    if (!ok) ++failures;
}

// Watchdog: reports FAIL and exits when the event loop is stuck (the scenario's own time limit).
inline void armWatchdog(unsigned seconds) {
    signal(SIGALRM, [](int) {
        const char msg[] = "FAIL watchdog: the scenario hung\n";
        (void)!write(STDOUT_FILENO, msg, sizeof msg - 1);
        _exit(1);
    });
    alarm(seconds);
}

inline std::string slurp(const fs::path &p) {
    std::ifstream in(p);
    std::stringstream text;
    text << in.rdbuf();
    return text.str();
}
inline bool has(const std::string &text, const std::string &needle) { return text.find(needle) != std::string::npos; }

// Whether word appears in text as a complete letter string (neither neighbor is an ASCII letter). An "ni" that happens to appear in fcitx5's own log (such as in "unicode") does not count as a leak.
inline bool containsWord(const std::string &text, const std::string &word) {
    auto letter = [](char c) { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z'); };
    if (word.empty()) return false;
    for (size_t p = text.find(word); p != std::string::npos; p = text.find(word, p + 1)) {
        const size_t end = p + word.size();
        if ((p == 0 || !letter(text[p - 1])) && (end >= text.size() || !letter(text[end]))) return true;
    }
    return false;
}

inline long long nowMs() {
    return std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
}

// Fake Gateway snapshot (see fake-gateway/src/main.rs).
struct Snapshot {
    int sessions = 0;
    std::map<std::string, int> calls;
    std::vector<std::string> keys; // received virtual keys, hex, in order
    int count(const std::string &method) const {
        auto it = calls.find(method);
        return it == calls.end() ? 0 : it->second;
    }
    // Appended after the check name on failure, to show what the fake Gateway actually received (no pinyin or candidate text).
    std::string describe() const {
        std::string out = "sessions=" + std::to_string(sessions);
        for (const auto &c : calls) out += " " + c.first + "=" + std::to_string(c.second);
        out += " keys=";
        for (size_t i = 0; i < keys.size(); ++i) out += (i ? " " : "") + keys[i];
        return "[fake Gateway saw: " + out + "]";
    }
};

// Fake Gateway subprocess. Terminated on destruction. It can be stopped and restarted (same socket).
class Gateway {
public:
    // When tcp is true, listens on 127.0.0.1:<port>; otherwise listens on the unix socket in the directory.
    Gateway(const fs::path &dir, bool tcp = false, int port = 0) : snapshot_(dir / "gateway.snapshot") {
        target_ = tcp ? "tcp:127.0.0.1:" + std::to_string(port) : "unix:" + (dir / "gateway.sock").string();
        start();
    }
    ~Gateway() { stop(); }
    bool ready() const { return ready_; }
    // The value of PINSHUO_MINI_GATEWAY.
    const std::string &target() const { return target_; }

    void stop() {
        if (pid_ > 0) {
            kill(pid_, SIGTERM);
            waitpid(pid_, nullptr, 0);
            pid_ = -1;
        }
        ready_ = false;
    }
    // Restart: a fresh Gateway; sessions and compositions are all lost.
    void restart() {
        stop();
        fs::remove(snapshot_);
        start();
    }
    // Reads a snapshot taken after this call started. Waiting a fixed time is not enough: on a busy CI runner the writer can stall.
    // The write in progress right now (seq + 1) may have read the state before the latest call, so wait for seq + 2.
    Snapshot snap() const {
        const long long want = seq() + 2;
        const long long deadline = nowMs() + 5000; // a stopped Gateway writes nothing; its last snapshot is returned
        while (pid_ > 0 && seq() < want && nowMs() < deadline) std::this_thread::sleep_for(std::chrono::milliseconds(5));
        Snapshot s;
        std::istringstream in(slurp(snapshot_));
        for (std::string line; std::getline(in, line);) {
            const size_t eq = line.find('=');
            if (eq == std::string::npos) continue;
            const std::string name = line.substr(0, eq), value = line.substr(eq + 1);
            if (name == "seq") continue;
            if (name == "sessions") s.sessions = std::stoi(value);
            else if (name == "keys") {
                std::istringstream ks(value);
                for (std::string k; ks >> k;) s.keys.push_back(k);
            } else s.calls[name] = std::stoi(value);
        }
        return s;
    }

private:
    long long seq() const { // the first line of the snapshot: seq=<number of the write>
        const std::string text = slurp(snapshot_);
        return text.rfind("seq=", 0) == 0 ? std::stoll(text.substr(4)) : 0;
    }
    void start() {
        int out[2];
        if (pipe(out) != 0) return;
        pid_ = fork();
        if (pid_ == 0) {
            prctl(PR_SET_PDEATHSIG, SIGKILL);
            dup2(out[1], STDOUT_FILENO);
            close(out[0]);
            close(out[1]);
            execl(PINSHUO_FAKE_GATEWAY, PINSHUO_FAKE_GATEWAY, "--listen", target_.c_str(), "--snapshot", snapshot_.c_str(), (char *)nullptr);
            _exit(127);
        }
        close(out[1]);
        char line[16] = {};
        ready_ = read(out[0], line, sizeof line - 1) > 0 && has(line, "ready");
        close(out[0]);
    }
    pid_t pid_ = -1;
    bool ready_ = false;
    fs::path snapshot_;
    std::string target_;
};

// What is recorded: commits, forwards, and the thread that calls the input box callbacks (the core's rendering and commit must run on the fcitx5 main thread).
struct Rec {
    std::vector<std::string> commits;
    std::set<std::thread::id> threads;
    std::set<std::string> shownPreedits, shownCandidates; // for the log privacy check
};

class Field : public fcitx::InputContext {
public:
    Field(fcitx::InputContextManager &manager, Rec *rec) : fcitx::InputContext(manager, "wayland"), rec_(rec) {
        setCapabilityFlags({fcitx::CapabilityFlag::Preedit, fcitx::CapabilityFlag::FormattedPreedit, fcitx::CapabilityFlag::ClientUnfocusCommit});
    }
    ~Field() override { destroy(); }
    const char *frontend() const override { return "wayland"; }
    void commitStringImpl(const std::string &text) override {
        rec_->commits.push_back(text);
        rec_->threads.insert(std::this_thread::get_id());
    }
    void deleteSurroundingTextImpl(int, unsigned int) override {}
    void forwardKeyImpl(const fcitx::ForwardKeyEvent &) override {}
    void updatePreeditImpl() override {
        rec_->threads.insert(std::this_thread::get_id());
        const std::string pre = inputPanel().clientPreedit().toString();
        if (!pre.empty()) rec_->shownPreedits.insert(pre);
        if (auto list = inputPanel().candidateList())
            for (int i = 0; i < list->size(); ++i) rec_->shownCandidates.insert(list->candidate(i).text().toString());
    }

private:
    Rec *rec_;
};

// The runtime environment of a scenario: the input box, the fake Gateway, and the state the user sees.
struct Ctx {
    fcitx::Instance *instance = nullptr;
    std::unique_ptr<Field> ic;
    Rec rec;
    Gateway *gw = nullptr;
    std::thread::id mainThread = std::this_thread::get_id();

    // Returns whether the input method swallowed the key (keys not swallowed go back to the application).
    bool key(const char *name, bool release = false) {
        fcitx::KeyEvent event(ic.get(), fcitx::Key(name), release);
        ic->keyEvent(event);
        return event.filtered();
    }
    std::string pre() { return ic->inputPanel().clientPreedit().toString(); }
    std::vector<std::string> cands() {
        std::vector<std::string> out;
        if (auto list = ic->inputPanel().candidateList())
            for (int i = 0; i < list->size(); ++i) out.push_back(list->candidate(i).text().toString());
        return out;
    }
    int highlight() { // highlighted row in the candidate window; -1 if there is no candidate window
        auto list = ic->inputPanel().candidateList();
        return list && list->size() > 0 ? list->cursorIndex() : -1;
    }
    Snapshot gwsnap() { return gw ? gw->snap() : Snapshot(); }
    void type(std::initializer_list<const char *> names) {
        for (const char *name : names) key(name);
    }
};

// Step-by-step script in the event loop: each step runs delayMs after the previous one. The event loop keeps running while waiting, so timers and background-thread-to-main-thread posts are all handled.
struct Step {
    int delayMs;
    std::function<void(Ctx &)> fn;
};

// Sandbox: temporary directory, XDG environment, and only the plugin and input method entries of this test are visible to fcitx5.
class Sandbox {
public:
    Sandbox(const fs::path &buildDir, bool installed) {
        char tmpl[] = "/tmp/pinshuo-mini-fcitx5-test.XXXXXX";
        if (mkdtemp(tmpl) == nullptr) std::abort();
        dir = tmpl;
        const fs::path data = dir / "data" / "fcitx5";
        for (const auto &d : {dir / "home", data / "addon", data / "inputmethod", dir / "config", dir / "cache", dir / "run"}) fs::create_directories(d);
        fs::permissions(dir / "run", fs::perms::owner_all);
        // installed:uses the installed files (the confs in buildDir/install find the library in fcitx5's own library directory); otherwise uses the ones in the build tree (the library by absolute path).
        const fs::path conf = installed ? buildDir / "install" : buildDir;
        fs::copy_file(conf / "pinshuo-mini.conf", data / "addon" / "pinshuo-mini.conf");
        fs::copy_file(buildDir / "inputmethod" / "pinshuo-mini.conf", data / "inputmethod" / "pinshuo-mini.conf");
        // A second input method entry used only by the tests: the same plugin under a different name, serving as the "other input method" for "switch input method". Written only to the temporary directory, never to the installed package.
        std::ofstream(data / "inputmethod" / "pinshuo-mini-alt.conf") << "[InputMethod]\nName=PinshuoMiniAlt\nLangCode=zh_CN\nAddon=pinshuo-mini\nConfigurable=False\n";
        setenv("HOME", (dir / "home").c_str(), 1);
        setenv("XDG_CONFIG_HOME", (dir / "config").c_str(), 1);
        setenv("XDG_DATA_HOME", (dir / "data").c_str(), 1);
        setenv("XDG_CACHE_HOME", (dir / "cache").c_str(), 1);
        setenv("XDG_RUNTIME_DIR", (dir / "run").c_str(), 1);
    }
    ~Sandbox() {
        std::error_code ignored;
        fs::remove_all(dir, ignored);
    }
    fs::path dir;
};

// fcitx5 writes its log to stderr. While running, fd 2 is pointed at a file, which this process reads afterwards to check.
class StderrCapture {
public:
    explicit StderrCapture(const fs::path &path) {
        std::fflush(stderr);
        saved_ = dup(STDERR_FILENO);
        const int fd = open(path.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0600);
        if (fd >= 0) {
            dup2(fd, STDERR_FILENO);
            close(fd);
        }
    }
    ~StderrCapture() {
        std::fflush(stderr);
        dup2(saved_, STDERR_FILENO);
        close(saved_);
    }

private:
    int saved_ = -1;
};

inline void setInputMethodGroup(fcitx::Instance &instance) {
    instance.inputMethodManager().reset([](fcitx::InputMethodManager &m) {
        fcitx::InputMethodGroup group("Default");
        group.inputMethodList().push_back(fcitx::InputMethodGroupItem("pinshuo-mini"));
        group.inputMethodList().push_back(fcitx::InputMethodGroupItem("pinshuo-mini-alt"));
        group.setDefaultInputMethod("pinshuo-mini");
        m.addEmptyGroup("Default");
        m.setGroup(group);
        m.setGroupOrder({"Default"});
    });
    instance.inputMethodManager().setCurrentGroup("Default");
}

// Runs a set of steps in the in-process fcitx5. Returns fcitx5's log. When withIc is false, no input box is created (used by the load tests).
inline std::string runSteps(Ctx &ctx, const fs::path &sandbox, std::vector<Step> steps, std::function<void(Ctx &)> afterLoad = nullptr, bool withIc = true) {
    const fs::path logPath = sandbox / "fcitx.log";
    {
        StderrCapture capture(logPath);
        char program[] = "harness";
        char daemon[] = "-D";
        char *args[] = {program, daemon, nullptr};
        fcitx::Instance instance(2, args);
        ctx.instance = &instance;
        instance.addonManager().registerDefaultLoader(nullptr); // the host must register the default loader first, or the plugin is not loaded
        std::vector<std::unique_ptr<fcitx::EventSourceTime>> timers;
        std::function<void(size_t)> run = [&](size_t i) {
            if (i >= steps.size()) {
                ctx.ic.reset(); // destroy the input box: the session closes here (if still open)
                instance.exit();
                return;
            }
            auto go = [&, i] {
                steps[i].fn(ctx);
                run(i + 1);
            };
            if (steps[i].delayMs <= 0) return go();
            timers.push_back(instance.eventLoop().addTimeEvent(CLOCK_MONOTONIC, fcitx::now(CLOCK_MONOTONIC) + steps[i].delayMs * 1000ULL, 1,
                                                                [go](fcitx::EventSourceTime *, uint64_t) {
                                                                    go();
                                                                    return false;
                                                                }));
        };
        instance.eventDispatcher().schedule([&]() {
            setInputMethodGroup(instance);
            if (afterLoad) afterLoad(ctx);
            if (withIc) {
                ctx.ic = std::make_unique<Field>(instance.inputContextManager(), &ctx.rec);
                ctx.ic->focusIn();
            }
            run(0);
        });
        armWatchdog(60);
        instance.exec();
        alarm(0);
    }
    return slurp(logPath);
}

} // namespace pt
