"""Measure Sen's private resident memory on local pages in a fresh profile."""
import argparse
from collections import Counter
import ctypes as c
from ctypes import wintypes as w
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import tempfile
import threading
import time

PAGE = b"""<!doctype html><meta charset=utf-8><title>Sen RAM fixture</title>
<h1>Sen RAM fixture</h1><script>
window.fixture = new Uint8Array(4 * 1024 * 1024);
for (let i = 0; i < fixture.length; i += 4096) fixture[i] = 42;
const list = document.createElement("ul");
for (let i = 0; i < 400; i++) {
  const item = document.createElement("li");
  item.textContent = "Fixture item " + i;
  list.appendChild(item);
}
document.body.appendChild(list);
fetch("/ready" + location.pathname);
</script>"""

def bind(library, name, result, *args):
    fn = getattr(library, name)
    fn.argtypes, fn.restype = args, result
    return fn

class ProcessEntry(c.Structure):
    _fields_ = [
        ("size", w.DWORD), ("usage", w.DWORD), ("pid", w.DWORD),
        ("heap", c.c_size_t), ("module", w.DWORD), ("threads", w.DWORD),
        ("parent", w.DWORD), ("priority", w.LONG), ("flags", w.DWORD),
        ("name", w.WCHAR * 260),
    ]

class MemoryCounters(c.Structure):
    _fields_ = [
        ("size", w.DWORD), ("faults", w.DWORD), ("standard", c.c_size_t * 8),
        ("private_commit", c.c_size_t), ("private_rss", c.c_size_t),
        ("shared_commit", c.c_uint64),
    ]

def private_memory(pid):
    kernel = c.windll.kernel32
    snapshot = bind(kernel, "CreateToolhelp32Snapshot", w.HANDLE, w.DWORD, w.DWORD)(2, 0)
    if not snapshot or snapshot == c.c_void_p(-1).value:
        raise OSError("Could not enumerate the process tree")
    close = bind(kernel, "CloseHandle", w.BOOL, w.HANDLE)
    first = bind(kernel, "Process32FirstW", w.BOOL, w.HANDLE, c.POINTER(ProcessEntry))
    advance = bind(kernel, "Process32NextW", w.BOOL, w.HANDLE, c.POINTER(ProcessEntry))
    open_process = bind(kernel, "OpenProcess", w.HANDLE, w.DWORD, w.BOOL, w.DWORD)
    read_memory = bind(kernel, "K32GetProcessMemoryInfo", w.BOOL, w.HANDLE, c.POINTER(MemoryCounters), w.DWORD)
    entry = ProcessEntry(size=c.sizeof(ProcessEntry))
    tree = {}
    try:
        found = first(snapshot, c.byref(entry))
        while found:
            tree.setdefault(entry.parent, []).append(entry.pid)
            found = advance(snapshot, c.byref(entry))
    finally:
        close(snapshot)

    queue = [pid]
    seen = set()
    resident = committed = 0
    for process in queue:
        if process in seen:
            continue
        seen.add(process)
        queue.extend(tree.get(process, []))
        handle = open_process(0x1000, False, process)
        if not handle:
            if process == pid:
                raise OSError("Browser process is unavailable")
            continue
        try:
            counters = MemoryCounters(size=c.sizeof(MemoryCounters))
            if read_memory(handle, c.byref(counters), counters.size):
                resident += counters.private_rss
                committed += counters.private_commit
            elif process == pid:
                raise OSError("Windows did not return private working set")
        finally:
            close(handle)
    return [round(value / (1024 * 1024), 2) for value in (resident, committed)]

def wait_for(predicate, label, timeout=14):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(0.12)
    raise RuntimeError(f"Timed out waiting for {label}")

class BrowserWindow:
    def __init__(self, pid):
        user = c.windll.user32
        window_pid = bind(user, "GetWindowThreadProcessId", w.DWORD, w.HWND, c.POINTER(w.DWORD))
        visible = bind(user, "IsWindowVisible", w.BOOL, w.HWND)
        title = bind(user, "GetWindowTextW", c.c_int, w.HWND, w.LPWSTR, c.c_int)
        visit = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
        enum = bind(user, "EnumWindows", w.BOOL, visit, w.LPARAM)
        self.rect = bind(user, "GetClientRect", w.BOOL, w.HWND, c.POINTER(w.RECT))
        self.to_screen = bind(user, "ClientToScreen", w.BOOL, w.HWND, c.POINTER(w.POINT))
        self.from_screen = bind(user, "ScreenToClient", w.BOOL, w.HWND, c.POINTER(w.POINT))
        self.dpi = bind(user, "GetDpiForWindow", w.UINT, w.HWND)
        self.child_at = bind(user, "ChildWindowFromPointEx", w.HWND, w.HWND, w.POINT, w.UINT)
        self.post = bind(user, "PostMessageW", w.BOOL, w.HWND, w.UINT, w.WPARAM, w.LPARAM)

        def find():
            windows = []
            @visit
            def match(hwnd, _):
                owner = w.DWORD()
                window_pid(hwnd, c.byref(owner))
                label = c.create_unicode_buffer(64)
                if owner.value == pid and visible(hwnd) and title(hwnd, label, len(label)) and label.value == "Sen Browser":
                    windows.append(hwnd)
                return True
            enum(match, 0)
            return windows[0] if windows else None

        self.hwnd = wait_for(find, "browser window")

    def click(self, *, tab=None, count=None):
        rect = w.RECT()
        self.rect(self.hwnd, c.byref(rect))
        scale = self.dpi(self.hwnd) / 96
        if tab is None:
            offset = 290 if rect.right / scale > 920 else 223
            point = w.POINT(round(rect.right - offset * scale), round(24 * scale))
        else:
            width = max(90 * scale, (rect.right - (16 + (count - 1) * 2) * scale) / count)
            point = w.POINT(round(8 * scale + tab * (width + 2 * scale) + width / 2), round(64 * scale))
        self.to_screen(self.hwnd, c.byref(point))
        target = self.hwnd
        while True:
            client = w.POINT(point.x, point.y)
            self.from_screen(target, c.byref(client))
            child = self.child_at(target, client, 7)
            if child == target or not child:
                break
            target = child
        if target == self.hwnd:
            raise RuntimeError("Could not locate the Sen toolbar view")
        position = (client.y << 16) | (client.x & 0xffff)
        self.post(target, 0x0201, 1, position)  # WM_LBUTTONDOWN
        time.sleep(0.1)
        self.post(target, 0x0202, 0, position)  # WM_LBUTTONUP

    def close(self):
        self.post(self.hwnd, 0x0010, 0, 0)

def samples(pid):
    measurements = []
    for _ in range(5):
        measurements.append(private_memory(pid))
        time.sleep(1)
    return {"samples": measurements, "median": [statistics.median(metric) for metric in zip(*measurements)]}

def run_trial(exe, tab_count, port, ready, sleep, run_number):
    with tempfile.TemporaryDirectory(prefix="sen-ram-", ignore_cleanup_errors=True) as temp:
        profile = Path(temp, "SenBrowser")
        profile.mkdir()
        paths = [f"/{run_number}/{tab}" for tab in range(tab_count)]
        tabs = [{"url": f"http://127.0.0.1:{port}{path}", "title": "RAM fixture"} for path in paths]
        session = {"active_workspace": "Bench", "workspaces": [
            {"name": "Bench", "tabs": tabs, "active_tab": 0, "split_tab": None}
        ]}
        device = {"device_id": "1" * 32, "session": session}
        (profile / "workspace-session.json").write_text(json.dumps(device))
        (profile / "settings.json").write_text(json.dumps({"auto_sleep_tabs": False, "adblock_enabled": False}))
        env = {**os.environ, "APPDATA": temp, "LOCALAPPDATA": temp,
               "CURL_COOKIE_JAR_PATH": str(Path(temp, "cookies.db"))}
        browser = subprocess.Popen([str(exe)], cwd=exe.parent, env=env)
        window = None
        try:
            window = BrowserWindow(browser.pid)
            wait_for(lambda: ready[paths[0]], paths[0])
            for index, path in enumerate(paths[1:], start=1):
                window.click(tab=index, count=tab_count)
                wait_for(lambda: ready[path], path)
            time.sleep(3)
            before = samples(browser.pid)
            if sleep:
                window.click()  # RAM Lite toolbar button
            time.sleep(10)
            after = samples(browser.pid)
            window.click(tab=0, count=tab_count)
            if sleep:
                wait_for(lambda: ready[paths[0]] >= 2, "reload of sleeping tab")
            else:
                time.sleep(1)
                if ready[paths[0]] != 1:
                    raise RuntimeError("Control tab unexpectedly reloaded")
            return {"trial": run_number, "mode": "sleep" if sleep else "control", "before": before, "after": after}
        finally:
            if window:
                window.close()
            try:
                browser.wait(timeout=6)
            except subprocess.TimeoutExpired:
                browser.terminate()
                browser.wait(timeout=5)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("browser", type=Path, help="Path to sen-browser.exe beside runtime/webkit")
    parser.add_argument("--tabs", type=int, default=8, choices=range(2, 13))
    parser.add_argument("--pairs", type=int, default=3, choices=range(1, 6))
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if os.name != "nt":
        parser.error("Windows is required")
    c.windll.user32.SetProcessDPIAware()
    exe = args.browser.resolve(strict=True)
    ready = Counter()

    class FixtureHandler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path.startswith("/ready/"):
                ready[self.path.removeprefix("/ready")] += 1
                self.send_response(204)
                self.end_headers()
            elif self.path.count("/") == 2:
                self.send_response(200)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(PAGE)))
                self.send_header("Cache-Control", "no-store")
                self.end_headers()
                self.wfile.write(PAGE)
            else:
                self.send_error(404)

        def log_message(self, *_):
            pass

    result = {
        "windows": platform.version(), "tabs": args.tabs, "fixture_buffer_mib_per_tab": 4,
        "binary_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
        "metrics": ["private_working_set_mib", "private_commit_mib"], "trials": [],
    }
    with ThreadingHTTPServer(("127.0.0.1", 0), FixtureHandler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            for pair in range(args.pairs):
                for sleep in ([True, False] if pair % 2 == 0 else [False, True]):
                    trial = run_trial(exe, args.tabs, server.server_port, ready, sleep, len(result["trials"]) + 1)
                    result["trials"].append(trial)
                    print(trial["mode"], trial["before"]["median"], "->", trial["after"]["median"], flush=True)
        finally:
            server.shutdown()
    if args.output:
        args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")

if __name__ == "__main__":
    main()
