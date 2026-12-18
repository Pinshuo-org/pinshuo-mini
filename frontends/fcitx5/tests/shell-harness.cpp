// Direct test of the shell callback table: no Gateway; calls the shell's PinshuoHost callbacks directly (src/shell.cpp is compiled into this executable); tasks are made with the core's test hook pinshuo_test_task_new,
// checking that the shell translates "timers, return to the main thread, task ownership" correctly. Requires the core to be built with the test-hooks feature (the installed package does not have it).
// The core's current synchronous controller does not call timers or posters; they are part of the UiHost contract, reserved for future event streams. This test makes sure the shell half is right.
//
// Usage: shell-harness <scenario> <build dir>
//   timer-fires        the 80 ms timer fires about 80 ms later (precision argument 1 microsecond; with 0, fcitx5 stretches it to about 200 ms), the task runs once, and is released only on cancel
//   timer-cancel       cancelled before firing: task does not run, released exactly once
//   poster-thread      posted from another thread: does not run on the posting thread; runs once on the fcitx5 main thread, then released once
//   poster-many        8 threads each post 50: all run once on the main thread and are released once
//   poster-ic-gone     posted after the input context is destroyed: task does not run, released once
//   poster-detached    posted after the scheduler is torn down: task does not run, released once when the scheduler is destroyed
#include <atomic>
#include <deque>

#include "harness.h"
#include "shell.h"

extern "C" PinshuoTask *pinshuo_test_task_new(void (*run)(void *), void (*dropped)(void *), void *arg);

namespace {
using namespace pt;
using pinshuo_mini::Ic;
using pinshuo_mini::Shell;

struct Probe {
    std::atomic<int> runs{0}, drops{0};
    std::thread::id ranOn;
    std::atomic<long long> ranAt{0};
};
PinshuoTask *task(Probe &p) {
    return pinshuo_test_task_new(
        [](void *a) {
            auto *q = static_cast<Probe *>(a);
            q->ranOn = std::this_thread::get_id();
            q->ranAt = nowMs();
            ++q->runs;
        },
        [](void *a) { ++static_cast<Probe *>(a)->drops; }, &p);
}

struct World {
    std::unique_ptr<Shell> shell;
    std::unique_ptr<Ic> ic;
    const PinshuoHost &host = Shell::hostOps;
    Probe probe;
    std::deque<Probe> many{400};
    long long startedAt = 0;
    void *handle = nullptr; // timer or poster
} world;

void setup(Ctx &c) {
    char err[256] = {};
    PinshuoMini *mini = pinshuo_mini_new(&Shell::hostOps, err, sizeof err);
    check(mini != nullptr, "the plugin core was created");
    world.shell = std::make_unique<Shell>(c.instance, mini);
    world.ic = std::make_unique<Ic>(*world.shell, c.ic.get());
}
void teardown(Ctx &) {
    world.ic.reset();
    world.shell.reset();
}

std::vector<Step> timerFires() {
    return {{0, [](Ctx &c) {
                 setup(c);
                 world.startedAt = nowMs();
                 world.handle = world.host.start_timer(world.ic.get(), 80000, task(world.probe));
             }},
            {400, [](Ctx &) {
                 const long long took = world.probe.ranAt - world.startedAt;
                 check(world.probe.runs == 1, "the timer ran its task once");
                 check(took >= 70 && took <= 140, "an 80 ms timer fired after " + std::to_string(took) + " ms (accuracy 1 µs; with accuracy 0 fcitx5 takes 200 ms or more)");
                 check(world.probe.ranOn == std::this_thread::get_id(), "the task ran on the fcitx5 main thread");
                 check(world.probe.drops <= 1, "the task was not freed more than once by firing");
                 world.host.cancel_timer(world.handle);
                 check(world.probe.drops == 1, "cancelling the fired timer freed the task exactly once");
             }},
            {0, teardown}};
}

std::vector<Step> timerCancel() {
    return {{0, [](Ctx &c) {
                 setup(c);
                 world.handle = world.host.start_timer(world.ic.get(), 80000, task(world.probe));
             }},
            {20, [](Ctx &) {
                 check(world.probe.runs == 0 && world.probe.drops == 0, "before the deadline the task neither ran nor was freed");
                 world.host.cancel_timer(world.handle);
                 check(world.probe.drops == 1, "cancelling freed the task exactly once");
             }},
            {300, [](Ctx &) {
                 check(world.probe.runs == 0, "the cancelled timer never ran its task");
                 check(world.probe.drops == 1, "the task was not freed again");
             }},
            {0, teardown}};
}

std::vector<Step> posterThread() {
    return {{0, [](Ctx &c) {
                 setup(c);
                 world.handle = world.host.poster_new(world.ic.get());
                 std::thread([] { world.host.poster_post(world.handle, task(world.probe)); }).join();
                 check(world.probe.runs == 0, "the posting thread did not run the task itself");
             }},
            {150, [](Ctx &c) {
                 check(world.probe.runs == 1, "the task ran once, from the main thread's event loop");
                 check(world.probe.ranOn == c.mainThread, "it ran on the fcitx5 main thread, not the posting thread");
                 check(world.probe.drops == 1, "the task was freed exactly once after running");
                 world.host.poster_free(world.handle);
             }},
            {0, teardown}};
}

std::vector<Step> posterMany() {
    return {{0, [](Ctx &c) {
                 setup(c);
                 world.handle = world.host.poster_new(world.ic.get());
                 std::vector<std::thread> threads;
                 for (int t = 0; t < 8; ++t)
                     threads.emplace_back([t] {
                         for (int i = 0; i < 50; ++i) world.host.poster_post(world.handle, task(world.many[t * 50 + i]));
                     });
                 for (auto &t : threads) t.join();
             }},
            {500, [](Ctx &c) {
                 int ran = 0, dropped = 0, onMain = 0;
                 for (auto &p : world.many) {
                     ran += p.runs == 1;
                     dropped += p.drops == 1;
                     onMain += p.ranOn == c.mainThread;
                 }
                 check(ran == 400, "all 400 tasks from 8 threads ran exactly once (" + std::to_string(ran) + ")");
                 check(onMain == 400, "all of them ran on the main thread");
                 check(dropped == 400, "all of them were freed exactly once");
                 world.host.poster_free(world.handle);
             }},
            {0, teardown}};
}

std::vector<Step> posterIcGone() {
    return {{0, [](Ctx &c) {
                 setup(c);
                 world.handle = world.host.poster_new(world.ic.get());
                 c.ic.reset(); // input context destroyed
                 std::thread([] { world.host.poster_post(world.handle, task(world.probe)); }).join();
             }},
            {150, [](Ctx &) {
                 check(world.probe.runs == 0, "a post for a destroyed input context is not run");
                 check(world.probe.drops == 1, "its task was freed exactly once");
                 world.host.poster_free(world.handle);
             }},
            {0, teardown}};
}

std::vector<Step> posterDetached() {
    return {{0, [](Ctx &c) {
                 setup(c);
                 world.handle = world.host.poster_new(world.ic.get());
                 world.shell->dispatcher.detach();
                 std::thread([] { world.host.poster_post(world.handle, task(world.probe)); }).join();
             }},
            {150, [](Ctx &) {
                 check(world.probe.runs == 0, "a post after the dispatcher was detached is not run");
                 world.host.poster_free(world.handle);
                 world.ic.reset();
                 world.shell.reset(); // scheduler destroyed: queued closures are released together with their tasks
                 check(world.probe.drops == 1, "its task was freed exactly once when the dispatcher went away");
             }}};
}

struct Scenario {
    const char *name;
    std::vector<Step> (*steps)();
};
const std::vector<Scenario> kScenarios = {{"timer-fires", timerFires},       {"timer-cancel", timerCancel},    {"poster-thread", posterThread},
                                          {"poster-many", posterMany},       {"poster-ic-gone", posterIcGone}, {"poster-detached", posterDetached}};
} // namespace

int main(int argc, char **argv) {
    if (argc < 3) {
        std::cerr << "usage: shell-harness <scenario> <build-dir>\n";
        return 2;
    }
    const Scenario *scenario = nullptr;
    for (const Scenario &s : kScenarios)
        if (std::string(argv[1]) == s.name) scenario = &s;
    if (!scenario) {
        std::cerr << "unknown scenario: " << argv[1] << "\n";
        return 2;
    }
    Sandbox box(argv[2], false);
    setenv("PINSHUO_MINI_GATEWAY", ("unix:" + (box.dir / "nobody-listens.sock").string()).c_str(), 1);
    Ctx ctx;
    const std::string fcitxLog = runSteps(ctx, box.dir, scenario->steps());
    check(!has(fcitxLog, "internal error"), "no panic was caught in the core");
    if (failures > 0) std::cout << "--- fcitx5 log ---\n" << fcitxLog << "--- end ---\n";
    std::cout << "shell " << scenario->name << (failures == 0 ? ": passed" : ": " + std::to_string(failures) + " failure(s)") << "\n";
    return failures == 0 ? 0 : 1;
}
