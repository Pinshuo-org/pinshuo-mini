#!/usr/bin/env python3
"""IBus 端到端场景:真实的 ibus-daemon 拉起真实的引擎进程,本脚本作为输入法客户端(IBus 的 GObject 接口)发按键、收信号。

用法:scenarios.py <假 Gateway 可执行文件> <unix socket 路径> <ibus-daemon 日志>
- 假 Gateway 由本脚本启动、杀掉、再启动,用来测 Gateway 断开和重连。
- 只输出场景名和 ok / FAIL,不输出输入或候选的文字。最后检查 ibus-daemon 日志里没有候选字。

退出码:全部通过 0,有失败 1。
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
# 假 Gateway 的候选字(见 frontends/core/tests/common/mod.rs)。日志里不应出现任何一个。
CANDIDATE_CHARS = set("你尼妮泥倪拟腻逆匿溺昵呢好号浩豪毫")

failures = []
context = GLib.MainContext.default()


def check(ok, label):
    print(("  ok   " if ok else "  FAIL ") + label, flush=True)
    if not ok:
        failures.append(label)


def pump(seconds):
    """让 GLib 主循环跑 seconds 秒(收信号用)。不是 sleep。"""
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
    """一个输入上下文,并记下引擎发来的预编辑、候选表和上屏。"""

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
    check(wait_until(lambda: engine_listed(bus)), "引擎出现在引擎列表里(名字 pinshuo-mini,显示名 拼说mini)")
    check(bus.set_global_engine(ENGINE), "设为全局引擎")

    c = Client(bus)
    c.ctx.focus_in()

    print("gateway-absent", flush=True)
    check(c.key(ord("n")) is False, "没有 Gateway 时字母键交还应用")
    pump(0.3)
    check(c.preedit is None and not c.commits, "没有 Gateway 时不出预编辑、不上屏")

    gw = start_gateway(binary, socket_path)
    try:
        print("compose-and-select", flush=True)
        check(c.type("ni"), "字母键 n、i 都被消费")
        check(wait_until(lambda: c.preedit == "ni"), "预编辑是拼音 ni")
        check(c.cursor == 2, "预编辑光标在末尾")
        check(wait_until(lambda: c.table is not None and len(c.table) == 5), "候选表第一页 5 个")
        check(c.table == list("你尼妮泥倪") and c.highlight == 0, "第一页是 你尼妮泥倪,高亮第一个")
        check(c.key(ord("1")), "数字 1 选词被消费")
        check(wait_until(lambda: c.commits == ["你"]), "数字 1 上屏第一个候选")
        check(wait_until(lambda: c.preedit is None and c.table is None), "上屏后预编辑和候选表都收起")

        print("space-commits-first", flush=True)
        c.commits.clear()
        check(c.type("ni") and c.key(KEY_SPACE), "ni 后按空格被消费")
        check(wait_until(lambda: c.commits == ["你"]), "空格上屏第一个候选")

        print("paging", flush=True)
        c.commits.clear()
        c.type("ni")
        wait_until(lambda: c.table is not None)
        check(c.key(KEY_PAGE_DOWN), "PgDn 被消费")
        check(wait_until(lambda: c.table == list("拟腻逆匿溺")), "翻到第二页")
        check(c.key(ord("1")), "第二页上按 1 被消费")
        check(wait_until(lambda: c.commits == ["拟"]), "第二页的第一个候选是 拟")
        wait_until(lambda: c.preedit is None)

        print("pass-through", flush=True)
        c.commits.clear()
        check(c.key(ord(".")) is False, "没有组合时句号交还应用")
        check(c.key(ord("n"), CTRL) is False, "Ctrl+n 交还应用")
        check(c.key(ord("n"), RELEASE) is False, "抬起事件交还应用")
        pump(0.3)
        check(c.preedit is None and not c.commits, "交还的按键不出预编辑、不上屏")
        check(c.key(ord("n")), "普通的 n 开始组合")
        check(wait_until(lambda: c.preedit == "n"), "预编辑是 n")
        check(c.key(KEY_ESCAPE), "Esc 取消组合被消费")
        check(wait_until(lambda: c.preedit is None), "取消后预编辑收起")

        print("focus-out-drops-composition", flush=True)
        c.commits.clear()
        c.type("ni")
        wait_until(lambda: c.preedit == "ni")
        c.ctx.focus_out()
        check(wait_until(lambda: c.preedit is None and c.table is None), "焦点离开后组合被丢弃")
        c.ctx.focus_in()
        c.type("hao")
        check(wait_until(lambda: c.table is not None and c.table[:1] == ["好"]), "重新获得焦点后输入新拼音")
        c.key(ord("1"))
        check(wait_until(lambda: c.commits == ["好"]), "选中第一个候选上屏")

        print("gateway-restart", flush=True)
        c.commits.clear()
        c.type("ni")
        wait_until(lambda: c.preedit == "ni")
        stop_gateway(gw)
        check(c.key(ord("n")) is False, "Gateway 断开时组合中的按键交还应用")
        check(wait_until(lambda: c.preedit is None and c.table is None), "Gateway 断开时丢弃组合")
        gw = start_gateway(binary, socket_path)
        check(c.key(ord("h")), "Gateway 重启后第一个字母重新开始组合")
        c.type("ao")
        check(wait_until(lambda: c.preedit == "hao"), "重连后预编辑正常")
        c.key(ord("1"))
        check(wait_until(lambda: c.commits == ["好"]), "重连后选词上屏")
    finally:
        stop_gateway(gw)

    print("daemon-log", flush=True)
    pump(0.2)
    with open(daemon_log, encoding="utf-8", errors="replace") as f:
        text = f.read()
    leaked = sorted({ch for ch in text if ch in CANDIDATE_CHARS})
    check(not leaked, "ibus-daemon 日志里没有候选字")
    return 1 if failures else 0


if __name__ == "__main__":
    code = main()
    print("FAILED: %d" % len(failures) if failures else "ALL PASSED", flush=True)
    sys.exit(code)
