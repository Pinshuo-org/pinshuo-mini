#!/usr/bin/env python3
"""IBus end-to-end scenarios: a real ibus-daemon starts a real engine process. This script acts as the input method client (IBus's GObject interface), sending key presses and receiving signals.

Usage: scenarios.py <fake Gateway executable> <unix socket path> <ibus-daemon log>
- This script starts, kills and restarts the fake Gateway, to test Gateway disconnect and reconnect.
- Only prints scenario names and ok / FAIL, never input or candidate text. Finally checks that the ibus-daemon log contains no candidate characters.

Exit code: 0 if all pass, 1 if any fail.
"""

import os
import subprocess
import sys
import time

import gi

gi.require_version("IBus", "1.0")
from gi.repository import GLib, IBus  # noqa: E402

ENGINE = "pinshuo-mini"
LONGNAME = "拼说mini"
KEY_ESCAPE = 0xFF1B
KEY_PAGE_DOWN = 0xFF56
KEY_SPACE = 0x20
CTRL = 1 << 2
RELEASE = 1 << 30
# Candidate characters of the fake Gateway (see frontends/core/tests/common/mod.rs). None of them should appear in the log.
CANDIDATE_CHARS = set("你尼妮泥倪拟腻逆匿溺昵呢好号浩豪毫")

failures = []
context = GLib.MainContext.default()


def check(ok, label):
    print(("  ok   " if ok else "  FAIL ") + label, flush=True)
    if not ok:
        failures.append(label)


def pump(seconds):
    """Runs the GLib main loop for seconds seconds (to receive signals). This is not a sleep."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        GLib.timeout_add(50, lambda: False)
        context.iteration(True)


def wait_until(cond, timeout=5.0):
    end = time.monotonic() + timeout
    while not cond():
        if time.monotonic() >= end:
            return False
        GLib.timeout_add(50, lambda: False)
        context.iteration(True)
    return True


class Client:
    """One input context; records the preedit, candidate table and commits sent by the engine."""

    def __init__(self, bus):
        self.ctx = bus.create_input_context("pinshuo-e2e")
        self.ctx.set_capabilities(IBus.Capabilite.PREEDIT_TEXT | IBus.Capabilite.LOOKUP_TABLE | IBus.Capabilite.FOCUS)
        self.preedit = None
        self.cursor = None
        self.table = None
        self.highlight = None
        self.commits = []
        self.hide_preedit_count = 0
        self.hide_lookup_count = 0
        self.ctx.connect("commit-text", self._on_commit)
        self.ctx.connect("update-preedit-text", self._on_preedit)
        self.ctx.connect("hide-preedit-text", self._on_hide_preedit)
        self.ctx.connect("update-lookup-table", self._on_lookup)
        self.ctx.connect("hide-lookup-table", self._on_hide_lookup)

    def _on_commit(self, _ctx, text):
        self.commits.append(text.get_text())

    def _on_preedit(self, _ctx, text, cursor, visible):
        self.preedit = text.get_text() if visible else None
        self.cursor = cursor

    def _on_hide_preedit(self, _ctx):
        self.preedit = None
        self.hide_preedit_count += 1

    def _on_lookup(self, _ctx, table, visible):
        if not visible:
            self.table = None
            return
        n = table.get_number_of_candidates()
        self.table = [table.get_candidate(i).get_text() for i in range(n)]
        self.highlight = table.get_cursor_pos()

    def _on_hide_lookup(self, _ctx):
        self.table = None
        self.hide_lookup_count += 1

    def key(self, keysym, state=0):
        return self.ctx.process_key_event(keysym, 0, state)

    def type(self, letters):
        return all(self.key(ord(ch)) for ch in letters)


def start_gateway(binary, socket_path):
    try:
        os.unlink(socket_path)
    except FileNotFoundError:
        pass
    proc = subprocess.Popen([binary, socket_path], stdout=subprocess.PIPE, text=True)
    if proc.stdout.readline().strip() != "ready":
        proc.kill()
        raise SystemExit("fake gateway did not start")
    return proc


def stop_gateway(proc):
    proc.terminate()
    proc.wait(timeout=10)


def connect_bus():
    end = time.monotonic() + 20
    while time.monotonic() < end:
        bus = IBus.Bus()
        if bus.is_connected():
            return bus
        pump(0.2)
    raise SystemExit("ibus-daemon did not start")


def engine_listed(bus):
    return any(d.get_name() == ENGINE and d.get_longname() == LONGNAME for d in bus.list_engines())


def main():
    binary, socket_path, daemon_log = sys.argv[1], sys.argv[2], sys.argv[3]
    IBus.init()
    bus = connect_bus()

    print("component", flush=True)
    check(wait_until(lambda: engine_listed(bus)), "engine appears in the engine list (name pinshuo-mini, display name 拼说mini)")
    check(bus.set_global_engine(ENGINE), "set as the global engine")

    c = Client(bus)
    c.ctx.focus_in()

    print("gateway-absent", flush=True)
    check(c.key(ord("n")) is False, "without a Gateway, letter keys go back to the application")
    pump(0.3)
    check(c.preedit is None and not c.commits, "without a Gateway, no preedit and no commit")

    gw = start_gateway(binary, socket_path)
    try:
        print("compose-and-select", flush=True)
        check(c.type("ni"), "letter keys n and i are consumed")
        check(wait_until(lambda: c.preedit == "ni"), "preedit is the pinyin ni")
        check(c.cursor == 2, "preedit cursor is at the end")
        check(wait_until(lambda: c.table is not None and len(c.table) == 5), "candidate table first page has 5 entries")
        check(c.table == list("你尼妮泥倪") and c.highlight == 0, "first page is 你尼妮泥倪, first one highlighted")
        check(c.key(ord("1")), "digit 1 selection is consumed")
        check(wait_until(lambda: c.commits == ["你"]), "digit 1 commits the first candidate")
        check(wait_until(lambda: c.preedit is None and c.table is None), "after the commit, preedit and candidate table are both hidden")

        print("space-commits-first", flush=True)
        c.commits.clear()
        check(c.type("ni") and c.key(KEY_SPACE), "space after ni is consumed")
        check(wait_until(lambda: c.commits == ["你"]), "space commits the first candidate")

        print("paging", flush=True)
        c.commits.clear()
        c.type("ni")
        wait_until(lambda: c.table is not None)
        check(c.key(KEY_PAGE_DOWN), "PgDn is consumed")
        check(wait_until(lambda: c.table == list("拟腻逆匿溺")), "turns to the second page")
        check(c.key(ord("1")), "digit 1 on the second page is consumed")
        check(wait_until(lambda: c.commits == ["拟"]), "the first candidate on the second page is 拟")
        wait_until(lambda: c.preedit is None)

        print("pass-through", flush=True)
        c.commits.clear()
        check(c.key(ord(".")) is False, "with no composition, the period goes back to the application")
        check(c.key(ord("n"), CTRL) is False, "Ctrl+n goes back to the application")
        check(c.key(ord("n"), RELEASE) is False, "release events go back to the application")
        pump(0.3)
        check(c.preedit is None and not c.commits, "returned keys produce no preedit and no commit")
        check(c.key(ord("n")), "a plain n starts a composition")
        check(wait_until(lambda: c.preedit == "n"), "preedit is n")
        check(c.key(KEY_ESCAPE), "Esc cancelling the composition is consumed")
        check(wait_until(lambda: c.preedit is None), "after cancel, preedit is hidden")

        print("focus-out-drops-composition", flush=True)
        c.commits.clear()
        c.type("ni")
        wait_until(lambda: c.preedit == "ni")
        c.ctx.focus_out()
        check(wait_until(lambda: c.preedit is None and c.table is None), "composition is discarded after focus leaves")
        c.ctx.focus_in()
        c.type("hao")
        check(wait_until(lambda: c.table is not None and c.table[:1] == ["好"]), "new pinyin is typed after focus returns")
        c.key(ord("1"))
        check(wait_until(lambda: c.commits == ["好"]), "the first candidate is selected and committed")

        print("gateway-restart", flush=True)
        c.commits.clear()
        c.type("ni")
        wait_until(lambda: c.preedit == "ni")
        stop_gateway(gw)
        check(c.key(ord("n")) is False, "keys during a composition go back to the application when the Gateway disconnects")
        check(wait_until(lambda: c.preedit is None and c.table is None), "composition is discarded when the Gateway disconnects")
        gw = start_gateway(binary, socket_path)
        check(c.key(ord("h")), "after a Gateway restart, the first letter starts a new composition")
        c.type("ao")
        check(wait_until(lambda: c.preedit == "hao"), "preedit works after reconnect")
        c.key(ord("1"))
        check(wait_until(lambda: c.commits == ["好"]), "selection and commit work after reconnect")
    finally:
        stop_gateway(gw)

    print("daemon-log", flush=True)
    pump(0.2)
    with open(daemon_log, encoding="utf-8", errors="replace") as f:
        text = f.read()
    leaked = sorted({ch for ch in text if ch in CANDIDATE_CHARS})
    check(not leaked, "no candidate character in the ibus-daemon log")
    return 1 if failures else 0


if __name__ == "__main__":
    code = main()
    print("FAILED: %d" % len(failures) if failures else "ALL PASSED", flush=True)
    sys.exit(code)
