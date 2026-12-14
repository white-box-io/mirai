"""UI smoke test through mirai-dev-mcp. Usage: python tools/ui-smoke.py [path\to\mirai.exe]

Starts Mirai with a scratch MIRAI_HOME (Dev MCP switched on in its preferences), opens a sample project and
a thread, then clicks, hovers, opens the command palette and the notification bell, and checks the process
is alive after every step. Needs ports 10130 and 10131 free (close your own Mirai first).
"""

import json
import os
import subprocess
import sys
import tempfile
import time
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "target", "debug", "mirai.exe")
MIRAI_MCP = "http://127.0.0.1:10130/mcp"
DEV_MCP = "http://127.0.0.1:10131/mcp"

failures = []


def rpc(url, tool, arguments=None):
    body = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": arguments or {}}}
    request = urllib.request.Request(url, json.dumps(body).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(request, timeout=30) as response:
        result = json.load(response)["result"]
    text = result["content"][0]["text"]
    if result.get("isError"):
        raise RuntimeError(f"{tool}: {text}")
    try:
        return json.loads(text)
    except json.JSONDecodeError:
        return text


def wait_for(url, seconds=40):
    end = time.time() + seconds
    while time.time() < end:
        try:
            body = {"jsonrpc": "2.0", "id": 1, "method": "ping"}
            urllib.request.urlopen(urllib.request.Request(url, json.dumps(body).encode()), timeout=2)
            return True
        except Exception:
            time.sleep(0.5)
    return False


def step(name, process, action):
    try:
        outcome = action()
        alive = process.poll() is None
        ok = alive
        detail = "" if outcome is None else f" -> {outcome}"
        if outcome is False:
            ok = False
    except Exception as error:
        ok, detail = False, f" -> {error}"
        alive = process.poll() is None
    print(f"[{'PASS' if ok else 'FAIL'}] {name}{detail} (alive={alive})")
    if not ok:
        failures.append(name)


def state(key=None):
    app = rpc(DEV_MCP, "ui_state")["app"]
    return app if key is None else app[key]


def close_dialog_with_escape():
    for _ in range(3):
        rpc(DEV_MCP, "ui_key", {"key": "escape"})
        time.sleep(0.6)
        if not state("dialog_open"):
            return True
    return False


def find_element(prefix):
    tree = rpc(DEV_MCP, "ui_tree")["elements"]
    return next((element for element in tree if element["id"].startswith(prefix)), None)


def main():
    scratch = tempfile.mkdtemp(prefix="mirai-smoke-")
    home = os.path.join(scratch, "home")
    project = os.path.join(scratch, "sample-project")
    os.makedirs(home)
    os.makedirs(project)
    with open(os.path.join(project, "README.md"), "w") as file:
        file.write("# sample\n")
    with open(os.path.join(home, "agents.json"), "w") as file:
        json.dump({"providerInstances": {}}, file)
    with open(os.path.join(home, "preferences.json"), "w") as file:
        json.dump({"dev_mcp": True}, file)
    environment = dict(os.environ, MIRAI_HOME=home)
    process = subprocess.Popen([EXE], env=environment, cwd=project)
    print(f"mirai pid {process.pid}, scratch {scratch}")
    try:
        if not (wait_for(MIRAI_MCP) and wait_for(DEV_MCP)):
            print("[FAIL] servers did not start (are ports 10130/10131 free?)")
            failures.append("start")
            return
        time.sleep(2)
        step("mirai-mcp project_create", process, lambda: rpc(MIRAI_MCP, "project_create", {"folder": project}) and None)
        step("mirai-mcp thread_new", process, lambda: rpc(MIRAI_MCP, "thread_new", {"cwd": project}) and None)
        time.sleep(1.5)
        step("tools/list has 10 tools", process, lambda: len(json.load(urllib.request.urlopen(urllib.request.Request(DEV_MCP, json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).encode())))["result"]["tools"]) == 10)
        step("ui_tree sees panels and buttons", process, lambda: len(rpc(DEV_MCP, "ui_tree")["elements"]) > 3)
        step("ui_state", process, lambda: state("page"))
        row = find_element("thread-")
        print("thread row:", row and row["id"])
        if row:
            step("click thread row", process, lambda: rpc(DEV_MCP, "ui_click", {"id": row["id"]}) and state("selected_thread") == row["id"][len("thread-"):])
            step("hover thread row", process, lambda: rpc(DEV_MCP, "ui_hover", {"id": row["id"]}) and None)
        else:
            failures.append("no thread row")
        step("ctrl-shift-p opens palette", process, lambda: rpc(DEV_MCP, "ui_key", {"key": "ctrl-shift-p"}) and (time.sleep(0.5) or state("dialog_open")))
        step("type into palette", process, lambda: rpc(DEV_MCP, "ui_type", {"text": "set"}) and None)
        step("screenshot", process, lambda: rpc(DEV_MCP, "ui_screenshot", {"path": os.path.join(scratch, "palette.png")})["path"])
        step("escape closes palette (first Escape clears the query)", process, close_dialog_with_escape)
        step("open notification bell", process, lambda: rpc(DEV_MCP, "ui_click", {"id": "notifications-toggle"}) and (time.sleep(0.4) or state("notifications")["open"]))
        step("wait for notification panel", process, lambda: rpc(DEV_MCP, "ui_wait", {"id": "notification-panel", "timeout_ms": 3000}) and None)
        step("close notification bell", process, lambda: rpc(DEV_MCP, "ui_key", {"key": "escape"}) and (time.sleep(0.5) or not state("notifications")["open"]))
        step("scroll sidebar", process, lambda: rpc(DEV_MCP, "ui_scroll", {"id": "sidebar", "dy": 100}) and None)
        step("ui_actions list", process, lambda: rpc(DEV_MCP, "ui_actions", {"filter": "palette"})["count"] > 0)
    finally:
        process.terminate()
        try:
            process.wait(10)
        except subprocess.TimeoutExpired:
            process.kill()
    print("FAILED: " + ", ".join(failures) if failures else "ALL PASSED")
    sys.exit(1 if failures else 0)


main()
