// Plugin load test: the pinyin plugin (pinshuo-mini) is loaded in the in-process fcitx5.
// Address parsing itself (unix:/absolute/path, tcp:127.0.0.1:port, other forms refused, priority of the three sources) is covered by the core's Rust tests
// (core/src/config.rs, GatewayAddress in frontends/core). Here we test the behavior once the shell and the core are connected.
//
// Usage: load-harness <mode> <build dir> [--installed]
//   unix     PINSHUO_MINI_GATEWAY=unix:<fake Gateway socket>: plugin loads, one capability query reaches the fake Gateway
//   tcp      same, address is tcp:127.0.0.1:<port>
//   file     no environment variable; the address comes from $XDG_CONFIG_HOME/pinshuo-mini/frontend.toml
//   default  no environment variable and no config file; the address is the default socket $XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock
//   missing  none of the three sources (no XDG_RUNTIME_DIR): the plugin refuses to load, the error goes to the log, and the fake Gateway receives no requests
//   invalid  PINSHUO_MINI_GATEWAY=localhost:50051 (not an accepted form): same as missing, and does not fall back to the default socket
//   down     the address is valid but no Gateway is listening: the plugin loads as usual (unknown capabilities are only a warning), and loading finishes within the deadline
#include "harness.h"

#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>

namespace {
using namespace pt;

int freePort() {
    const int fd = socket(AF_INET, SOCK_STREAM, 0);
    sockaddr_in a{};
    a.sin_family = AF_INET;
    a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    socklen_t len = sizeof a;
    bind(fd, reinterpret_cast<sockaddr *>(&a), sizeof a);
    getsockname(fd, reinterpret_cast<sockaddr *>(&a), &len);
    close(fd);
    return ntohs(a.sin_port);
}

// how many copies of the core library are mapped in the process (deduplicated by path).
std::set<std::string> mappedCores() {
    std::set<std::string> paths;
    std::istringstream maps(slurp("/proc/self/maps"));
    for (std::string line; std::getline(maps, line);) {
        const size_t slash = line.find('/');
        if (slash != std::string::npos && has(line, "libpinshuo_mini_fcitx5_core.so")) paths.insert(line.substr(slash));
    }
    return paths;
}
} // namespace

int main(int argc, char **argv) {
    if (argc < 3) {
        std::cerr << "usage: load-harness <unix|tcp|file|default|missing|invalid|down> <build-dir> [--installed]\n";
        return 2;
    }
    const std::string mode = argv[1];
    if (mode != "unix" && mode != "tcp" && mode != "file" && mode != "default" && mode != "missing" && mode != "invalid" && mode != "down") {
        std::cerr << "unknown mode: " << mode << "\n";
        return 2;
    }
    const bool installed = argc > 3 && std::string(argv[3]) == "--installed";
    Sandbox box(argv[2], installed);
    std::unique_ptr<Gateway> gateway;
    const bool serving = mode != "down" && mode != "missing" && mode != "invalid";
    if (serving) {
        // default mode: the fake Gateway must listen on the default socket ($XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock).
        fs::path dir = box.dir;
        if (mode == "default") {
            dir = box.dir / "run" / "pinshuo-mini";
            fs::create_directories(dir);
        }
        gateway = std::make_unique<Gateway>(dir, mode == "tcp", mode == "tcp" ? freePort() : 0);
        if (!gateway->ready()) {
            std::cout << "FAIL the fake Gateway did not start\n";
            return 1;
        }
    }
    unsetenv("PINSHUO_MINI_GATEWAY");
    if (mode == "unix" || mode == "tcp") setenv("PINSHUO_MINI_GATEWAY", gateway->target().c_str(), 1);
    else if (mode == "invalid") setenv("PINSHUO_MINI_GATEWAY", "localhost:50051", 1);
    else if (mode == "down") setenv("PINSHUO_MINI_GATEWAY", ("unix:" + (box.dir / "nobody-listens.sock").string()).c_str(), 1);
    else if (mode == "file") {
        fs::create_directories(box.dir / "config" / "pinshuo-mini");
        std::ofstream(box.dir / "config" / "pinshuo-mini" / "frontend.toml") << "gateway = \"" << gateway->target() << "\"\n";
    }
    // missing: also removes the source of the default socket (XDG_RUNTIME_DIR). invalid: even with XDG_RUNTIME_DIR set, it must not fall back to the default socket.
    if (mode == "missing") unsetenv("XDG_RUNTIME_DIR");

    Ctx ctx;
    ctx.gw = gateway.get();
    bool loaded = false;
    const long long start = nowMs();
    const std::string fcitxLog = runSteps(
        ctx, box.dir,
        {{0, [&](Ctx &c) {
              loaded = c.instance->addonManager().addon("pinshuo-mini", false) != nullptr;
              if (loaded) {
                  const auto cores = mappedCores();
                  check(cores.size() == 1, "exactly one copy of the Rust core is mapped in the process");
                  if (installed) check(cores.size() == 1 && cores.begin()->rfind("/usr/", 0) == 0, "the core in the process is the installed one (under /usr/)");
              }
          }}},
        nullptr, false);
    const long long took = nowMs() - start;
    const Snapshot gw = ctx.gwsnap();

    if (serving) {
        check(loaded, "the addon pinshuo-mini was loaded");
        check(has(fcitxLog, "pinshuo-mini: loaded"), "the addon logged that it loaded");
        check(gw.count("GetCapabilities") == 1, "the one capability query reached the fake Gateway (and only one) " + gw.describe());
        check(has(fcitxLog, "gateway capabilities pinyin=usable"), "the log shows the Gateway's answer for pinyin");
        check(gw.count("OpenSession") == 0, "loading opens no session");
        check(!has(fcitxLog, "internal error"), "no panic was caught in the core");
    } else if (mode == "down") {
        check(loaded, "the addon was loaded although no Gateway answers");
        check(has(fcitxLog, "pinshuo-mini: gateway capabilities unknown"), "the unknown capability state is logged as a warning, not a failure");
        check(took < 8000, "loading returned within the bounded wait (took " + std::to_string(took) + " ms)");
    } else {
        check(!loaded, "the addon refused to load");
        check(has(fcitxLog, "pinshuo-mini: not loaded:"), "the refusal is logged with a reason");
        check(has(fcitxLog, "PINSHUO_MINI_GATEWAY"), "the reason names the environment variable");
        if (mode == "missing") check(has(fcitxLog, "XDG_RUNTIME_DIR"), "the reason also names the default socket's source");
    }
    if (failures > 0) std::cout << "--- fcitx5 log ---\n" << fcitxLog << "--- end ---\n";
    std::cout << "load " << mode << (failures == 0 ? ": passed" : ": " + std::to_string(failures) + " failure(s)") << "\n";
    return failures == 0 ? 0 : 1;
}
