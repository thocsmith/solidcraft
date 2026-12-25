#!/usr/bin/env python3
"""Photograph the real SolidCraft window from shot lists, for the "UI branches" workflow of a fork.

    shoot.py check LIST...                                    read the lists and report mistakes
    shoot.py run --app BIN --phase before|after --out DIR LIST...

The app runs in a virtual X display (Xvfb) and draws its 3D view on Mesa's software Vulkan driver.
It is driven over its control channel (docs/control-protocol.md) with the steps of the UI scenarios
(crates/ui-egui/tests/scenarios). Each flow gets a fresh app with empty settings and an empty home
folder, so no personal path or name can show. A step that fails ends its flow with a picture and
the names of everything on screen; the other flows go on, and the exit code is 1 at the end.
"""
import argparse
import json
import os
import re
import secrets
import shutil
import socket
import subprocess
import sys
import time

NAME = re.compile(r"[a-z0-9][a-z0-9-]*\Z")
VIEWS = ("iso", "front", "back", "top", "bottom", "left", "right", "home", "fit")
# A step's key, and the keys it may have beside it.
CLICK = {"shift", "ctrl", "alt", "double", "button"}
STEPS = {"start": set(), "edit": set(), "select": set(), "input": set(), "click": CLICK, "move": {"shift", "ctrl", "alt"}, "set": set(),
         "open_list": set(), "fold": set(), "key": {"shift", "ctrl", "alt", "cmd"}, "text": set(), "scroll": {"delta"}, "drag": {"shift", "ctrl", "steps", "button"},
         "call": {"params"}, "wait": set(), "frames": set(), "expect": set(), "shot": set(), "note": set()}
EXPECT = {"dialog", "errors", "bodies", "features", "shown_handles", "hidden_handles", "ok", "status"}
SCREEN = (1920, 1200)


class Stop(Exception):
    """A flow cannot go on; the text says why."""


# -- the lists ------------------------------------------------------------------------------------


def read_lists(paths):
    """[(lane, flows with their model filled in)], and what is wrong with them."""
    lists, wrong = [], []
    for path in paths:
        lane = os.path.splitext(os.path.basename(path))[0]
        try:
            data = json.load(open(path, encoding="utf-8"))
        except ValueError as e:
            wrong.append(f"{lane}: not JSON: {e}")
            continue
        models, flows, seen = data.get("models", {}), data.get("flows", []), set()
        for i, flow in enumerate(flows):
            at = f"{lane}: flow {flow.get('name', i)}"
            for key in set(flow) - {"name", "when", "sizes", "model", "view", "steps", "note"}:
                wrong.append(f"{at}: unknown key `{key}`")
            if not NAME.match(str(flow.get("name", ""))):
                wrong.append(f"{at}: `name` must be a-z, 0-9 and -")
            if flow.setdefault("when", "both") not in ("both", "before", "after"):
                wrong.append(f"{at}: `when` must be both, before or after")
            flow.setdefault("sizes", [[1280, 720]])
            for size in flow["sizes"]:
                if not (isinstance(size, list) and len(size) == 2 and all(isinstance(v, int) for v in size) and 320 <= size[0] <= SCREEN[0] and 240 <= size[1] <= SCREEN[1]):
                    wrong.append(f"{at}: size {size} must be [width, height], at most {list(SCREEN)}")
            model = flow.get("model", [])
            if isinstance(model, str) and model not in models:
                wrong.append(f"{at}: no model `{model}`")
            flow["model"] = models.get(model, []) if isinstance(model, str) else model
            for c in flow["model"]:
                if not isinstance(c, dict) or not isinstance(c.get("command"), str):
                    wrong.append(f"{at}: a model step needs `command`: {c}")
            view = flow.setdefault("view", "iso")
            if not isinstance(view, dict) and view not in VIEWS:
                wrong.append(f"{at}: unknown view `{view}`")
            for n, step in enumerate(flow.get("steps", []), 1):
                kinds = [k for k in step if k in STEPS] if isinstance(step, dict) else []
                if len(kinds) != 1:
                    wrong.append(f"{at}: step {n} needs exactly one of {', '.join(STEPS)}: {step}")
                    continue
                kind = kinds[0]
                extra = set(step) - STEPS[kind] - {kind, "when", "note"}
                if extra:
                    wrong.append(f"{at}: step {n} ({kind}) doesn't take {', '.join(sorted(extra))}")
                if kind == "expect" and set(step["expect"]) - EXPECT:
                    wrong.append(f"{at}: step {n}: `expect` takes only {', '.join(sorted(EXPECT))}")
                if kind == "shot":
                    if not NAME.match(str(step["shot"])):
                        wrong.append(f"{at}: step {n}: picture name `{step['shot']}` must be a-z, 0-9 and -")
                    if step["shot"] in seen:
                        wrong.append(f"{at}: step {n}: picture `{step['shot']}` is taken twice in this file")
                    seen.add(step["shot"])
        lists.append((lane, flows))
    return lists, wrong


# -- the app --------------------------------------------------------------------------------------


class App:
    def __init__(self, exe, display, work, size):
        shutil.rmtree(work, ignore_errors=True)
        for sub in ("home", "settings", "crashes", "runtime"):
            os.makedirs(os.path.join(work, sub), mode=0o700)
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        self.token, self.size, self.next = secrets.token_hex(32), size, 0
        env = {k: v for k, v in os.environ.items() if k in ("PATH", "VK_DRIVER_FILES", "VK_ICD_FILENAMES", "LD_LIBRARY_PATH")}
        env.update(HOME=f"{work}/home", XDG_CONFIG_HOME=f"{work}/home/.config", XDG_DATA_HOME=f"{work}/home/.local/share", XDG_CACHE_HOME="/tmp/shoot-cache",
                   XDG_RUNTIME_DIR=f"{work}/runtime", SOLIDCRAFT_SETTINGS_DIR=f"{work}/settings", SOLIDCRAFT_CRASH_DIR=f"{work}/crashes",
                   SOLIDCRAFT_CONTROL_TOKEN=self.token, DISPLAY=display, LANG="en_US.UTF-8", USER="user", DO_NOT_TRACK="1", RUST_BACKTRACE="1")
        self.log = open(f"{work}/app.log", "w+", encoding="utf-8", errors="replace")
        self.process = subprocess.Popen([exe, "--control", str(port)], env=env, cwd=f"{work}/home", stdout=self.log, stderr=subprocess.STDOUT)
        deadline = time.monotonic() + 180
        while True:
            if self.process.poll() is not None:
                raise Stop(f"the app ended with {self.process.returncode} while starting:\n{self.log_tail()}")
            try:
                self.socket = socket.create_connection(("127.0.0.1", port), timeout=180)
                break
            except OSError:
                if time.monotonic() > deadline:
                    raise Stop(f"the app never opened its control channel:\n{self.log_tail()}") from None
                time.sleep(0.2)
        self.lines = self.socket.makefile("rw", encoding="utf-8")
        while not self.ask("ui.inspect").get("viewport"):
            if time.monotonic() > deadline:
                raise Stop("the app never drew its window")
            time.sleep(0.2)

    def log_tail(self):
        self.log.flush()
        self.log.seek(0)
        return self.log.read()[-3000:]

    def reply(self, method, params=None):
        self.next += 1
        try:
            self.lines.write(json.dumps({"id": self.next, "token": self.token, "method": method, "params": params or {}}) + "\n")
            self.lines.flush()
            while True:
                line = self.lines.readline()
                if not line:
                    raise Stop(f"the app closed the connection at {method}:\n{self.log_tail()}")
                answer = json.loads(line)
                if answer.get("id") == self.next:
                    return answer
        except OSError as e:
            raise Stop(f"the app stopped answering at {method} ({e}):\n{self.log_tail()}") from None

    def ask(self, method, params=None):
        answer = self.reply(method, params)
        if answer.get("ok") is not True:
            raise Stop(f"{method} {json.dumps(params or {})}: {answer.get('error', answer)}")
        return answer.get("result") or {}

    def close(self):
        try:
            self.reply("app.quit", {"force": True})
            self.process.wait(20)
        except (Stop, subprocess.TimeoutExpired):
            pass
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()
        self.log.close()

    # What the steps need.

    def settle(self, least=0.4, limit=90):
        """Wait until queued input is through, the preview is done and nothing moves any more."""
        start, before, same = time.monotonic(), None, 0
        while True:
            now = self.ask("ui.inspect")
            busy = now.get("file_busy") or (now.get("preview") or {}).get("busy")
            state = json.dumps([now.get("camera"), now.get("dialog"), now.get("tool"), now.get("hover")], sort_keys=True)
            same = same + 1 if state == before and not busy else 0
            before = state
            passed = time.monotonic() - start
            if same >= 5 and passed >= least:
                return now
            if passed > limit:
                raise Stop(f"still busy after {limit} s (preview {now.get('preview')}, file {now.get('file_busy')})")
            time.sleep(0.05)

    def handles(self, prefix=""):
        return {h["name"]: (h["x"], h["y"]) for h in self.ask("ui.handles", {"prefix": prefix})}

    def at(self, target):
        """The screen point of a step's AT; a window row scrolled out of sight is scrolled to first."""
        if isinstance(target, list):
            return target
        name = target.get("handle", "") if isinstance(target, dict) else ""
        if not name:
            return self.ask("ui.at", target)
        looked = 0
        for _ in range(70):
            shown = self.handles()
            if name in shown and not (name.startswith("dialog:section:") and not self.in_card(shown, shown[name])):
                return shown[name]
            row = shown.get(name) or shown.get("dialog:row:" + name.removeprefix("dialog:"))
            foot = shown.get("dialog:ok") or shown.get("dialog:cancel")
            if foot and not row and name.startswith("dialog:") and looked < 36:
                # a row far out of sight isn't drawn at all: look down the window, then up
                looked += 1
                self.ask("ui.scroll", {"x": foot[0], "y": max(foot[1] - 60, 60), "delta": -90 if looked <= 12 else 90})
                self.settle(0.3)
                continue
            if not (row and foot):
                break
            self.ask("ui.scroll", {"x": row[0], "y": max(foot[1] - 60, 60), "delta": -60 if row[1] > foot[1] - 30 else 60})
            self.settle(0.3)
        near = sorted(n for n in self.handles(name.split(":")[0] + ":"))
        raise Stop(f"`{name}` is not on screen. There is: {', '.join(near) or 'nothing with that start'}")

    @staticmethod
    def in_card(shown, point):
        foot = shown.get("dialog:ok") or shown.get("dialog:cancel")
        return not foot or point[1] < foot[1] - 14

    def click(self, target, **mods):
        x, y = self.at(target)
        self.ask("ui.move", {"x": x, "y": y})
        self.settle(0.15)
        x, y = self.at(target)
        self.ask("ui.click", {"x": x, "y": y, **mods})
        return self.settle()

    def options(self, row):
        return {n: p for n, p in self.handles(f"dialog:{row}:").items()}

    def fill(self, row, value):
        if isinstance(value, bool):
            self.click({"handle": f"dialog:{row}"})
            return
        value = str(value)
        option = f"dialog:{row}:{value}"
        before = self.options(row)
        if option not in before:
            self.click({"handle": f"dialog:{row}"})
            opened = self.options(row)
            if option not in opened:
                if set(opened) - set(before):
                    raise Stop(f"`{row}` has no choice `{value}`. It has: {', '.join(n.removeprefix(f'dialog:{row}:') for n in opened)}")
                if before:
                    raise Stop(f"`{row}` has no choice `{value}`. It has: {', '.join(n.removeprefix(f'dialog:{row}:') for n in before)}")
                self.ask("ui.key", {"key": "A", "cmd": True})
                self.ask("ui.text", {"text": value})
                self.settle(0.6)
                return
        self.click({"handle": option})

    def screenshot(self, path):
        """The window once it stands still: two pictures alike, or the fifth (a text cursor blinks)."""
        last = None
        for _ in range(5):
            shot = self.ask("ui.screenshot", {"path": path})
            data = open(path, "rb").read()
            if data == last:
                break
            last = data
            time.sleep(0.25)
        return shot


# -- a flow ---------------------------------------------------------------------------------------


def expect(app, want):
    ui, doc = app.settle(), app.ask("document.inspect")
    dialog = ui.get("dialog")
    for key, value in want.items():
        if key == "dialog":
            text = json.dumps([dialog.get("command"), dialog.get("title")]) if dialog else None
            good, got = (dialog is None) if value is None else bool(text and str(value).lower() in text.lower()), text
        elif key == "ok":
            got = None if dialog is None else dialog.get("commands") is not None
            good = got == value
            got = f"{got} ({(dialog or {}).get('waiting') or (dialog or {}).get('error')})"
        elif key == "status":
            got = (ui.get("status") or {}).get("text")
            good = (got is None) if value is None else str(value) in (got or "")
        elif key in ("shown_handles", "hidden_handles"):
            shown = app.handles()
            got = [n for n in value if (n in shown) != (key == "shown_handles")]
            if key == "shown_handles":
                for n in [n for n in got if n.startswith("dialog:")]:
                    try:
                        app.at({"handle": n})
                        got.remove(n)
                    except Stop:
                        pass
            good = not got
        elif key == "bodies":
            got = len(doc.get("bodies", []))
            good = got == value
        else:
            steps = doc.get("timeline") or doc.get("features") or []
            got = len(steps) if key == "features" else sum(1 for s in steps if s.get("error"))
            good = got == value
        if not good:
            raise Stop(f"expected {key} {json.dumps(value)}, got {got}")


def step(app, s, take):
    kind = next(k for k in s if k in STEPS)
    v, mods = s[kind], {k: x for k, x in s.items() if k in STEPS[kind]}
    if kind == "start" or kind == "edit":
        app.ask("ui.start", {"command": v}) if kind == "start" else app.ask("ui.editFeature", {"feature": v})
        deadline = time.monotonic() + 60
        while True:
            now = app.settle()
            if now.get("dialog") or now.get("tool") or now.get("windows"):
                return
            if time.monotonic() > deadline or (now.get("status") or {}).get("text"):
                raise Stop(f"{kind} {v} opened nothing: {(now.get('status') or {}).get('text')}")
    elif kind == "select":
        app.ask("engine.execute", {"command": "select.set", "params": {"items": v}})
    elif kind == "input":
        inputs = (app.ask("ui.inspect").get("dialog") or {}).get("inputs", [])
        labels = [i["label"] for i in inputs]
        if v not in labels and v not in range(len(labels)):
            raise Stop(f"no pick box `{v}`. There is: {', '.join(labels)}")
        app.ask("ui.dialogInput", {"index": v if isinstance(v, int) else labels.index(v)})
    elif kind == "click":
        app.click(v, **mods)
    elif kind == "move":
        x, y = app.at(v)
        app.ask("ui.move", {"x": x, "y": y, **mods})
        app.settle(1.2)
        return
    elif kind == "drag":
        points = [app.at(p) for p in v]
        (x0, y0), (x1, y1) = points[0], points[-1]
        app.ask("ui.drag", {"x0": x0, "y0": y0, "x1": x1, "y1": y1, "via": points[1:-1], "steps": 8, **mods})
        app.settle(1.0)
    elif kind == "set":
        for row, value in v.items():
            app.fill(row, value)
    elif kind == "open_list":
        before = app.options(v)
        app.click({"handle": f"dialog:{v}"})
        if not set(app.options(v)) - set(before):
            raise Stop(f"`{v}` opened no list")
    elif kind == "fold":
        app.click({"handle": f"dialog:section:{v}"})
    elif kind == "key":
        app.ask("ui.key", {"key": v, **mods})
    elif kind == "text":
        app.ask("ui.text", {"text": v})
    elif kind == "scroll":
        x, y = app.at(v)
        app.ask("ui.scroll", {"x": x, "y": y, "delta": s.get("delta", -100)})
    elif kind == "call":
        app.ask(v, s.get("params"))
    elif kind in ("wait", "frames"):
        time.sleep(min(float(v) / (60 if kind == "frames" else 1), 20))
    elif kind == "expect":
        expect(app, v)
    elif kind == "shot":
        take(v)
        return
    if kind != "note":
        app.settle()


def run_flow(exe, display, lane, flow, size, phase, out, results):
    label = f"{lane}/{flow['name']} {size[0]}x{size[1]} {phase}"
    print(f"::group::{label}", flush=True)
    began, app, where, moved = time.monotonic(), None, "start of the app", False
    folder = os.path.join(out, lane)
    os.makedirs(folder, exist_ok=True)

    def file(name):
        return f"{name}.{phase}.{size[0]}x{size[1]}.png"

    def take(name, failed=None):
        # No hover text by accident: the pointer leaves the window unless the step before moved it.
        if not moved:
            app.ask("ui.move", {"x": -50, "y": -50})
        now = app.settle(0.6) if not failed else app.ask("ui.inspect")
        app.screenshot(os.path.join(folder, file(name)))
        dialog = now.get("dialog") or {}
        results.append({"lane": lane, "file": file(name), "flow": flow["name"], "failed": failed,
                        "window": dialog.get("title"), "ok_runs": dialog.get("commands"), "ok_waits_for": dialog.get("waiting"),
                        "window_error": dialog.get("error"), "preview_error": (now.get("preview") or {}).get("error"), "status": (now.get("status") or {}).get("text")})
        print(f"  picture {file(name)}: {dialog.get('title')}; OK runs {json.dumps(dialog.get('commands'))}"
              + "".join(f"; {k} {results[-1][k]}" for k in ("ok_waits_for", "window_error", "preview_error", "status") if results[-1][k]), flush=True)

    try:
        app = App(exe, display, "/tmp/shoot", size)
        app.ask("ui.resize", {"width": size[0], "height": size[1]})
        if app.ask("ui.home").get("open"):
            app.ask("ui.home", {"open": False})
        app.reply("ui.prefs", {"check_updates": False})
        first = app.settle(1.0)
        print(f"  renderer {first.get('renderer')}, adapter {first.get('adapter')}, started in {time.monotonic() - began:.1f} s", flush=True)
        for n, c in enumerate(flow["model"], 1):
            where = f"model command {n} ({c['command']})"
            app.ask("engine.execute", {"command": c["command"], "params": c.get("params") or {}})
        app.ask("engine.execute", {"command": "select.clear", "params": {}})
        where = "view"
        if isinstance(flow["view"], dict):
            app.ask("ui.camera", flow["view"])
        else:
            app.ask("ui.view", {"view": flow["view"]})
            app.ask("ui.view", {"view": "fit"})
        app.settle()
        for n, s in enumerate(flow.get("steps", []), 1):
            if s.get("when", "both") not in ("both", phase):
                continue
            where = f"step {n} {json.dumps(s)}"
            step(app, s, take)
            if not {"wait", "frames", "note", "expect", "shot"} & set(s):
                moved = "move" in s
        print(f"  done in {time.monotonic() - began:.1f} s")
        ok = True
    except Stop as e:
        ok = False
        print(f"::error title={label}::{where}: {str(e)[:1500]}".replace("\n", "%0A"))
        try:
            moved = True
            take(f"{flow['name']}-FAILED", f"{where}: {e}")
            print("  on screen: " + ", ".join(sorted(app.handles("dialog:"))))
        except (Stop, OSError, AttributeError) as also:
            results.append({"lane": lane, "file": None, "flow": flow["name"], "failed": f"{where}: {e}"})
            print(f"  no picture of the failure: {also}")
    finally:
        if app:
            app.close()
        print("::endgroup::", flush=True)
    return ok


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("action", choices=["check", "run"])
    ap.add_argument("--app")
    ap.add_argument("--phase", choices=["before", "after"])
    ap.add_argument("--out")
    ap.add_argument("lists", nargs="*")
    a = ap.parse_intermixed_args()
    # the app runs in its own folder
    if a.out:
        a.out = os.path.abspath(a.out)
    if a.app:
        a.app = os.path.abspath(a.app)
    lists, wrong = read_lists(a.lists)
    for line in wrong:
        print(f"::error title=Shot list::{line}")
    if wrong:
        return 1
    if a.action == "check":
        print(f"{sum(len(f) for _, f in lists)} flows in {len(lists)} lists read")
        return 0
    os.makedirs(a.out, exist_ok=True)
    display = ":97"
    screen = subprocess.Popen(["Xvfb", display, "-screen", "0", f"{SCREEN[0]}x{SCREEN[1]}x24", "-nolisten", "tcp"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    results, bad = [], []
    try:
        for _ in range(100):
            if os.path.exists("/tmp/.X11-unix/X97"):
                break
            time.sleep(0.1)
        for lane, flows in lists:
            for flow in flows:
                if flow["when"] not in ("both", a.phase):
                    continue
                for size in flow["sizes"]:
                    if not run_flow(os.path.abspath(a.app), display, lane, flow, size, a.phase, a.out, results):
                        bad.append(f"{lane}/{flow['name']} {size[0]}x{size[1]}")
    finally:
        screen.terminate()
        with open(os.path.join(a.out, f"shots.{a.phase}.json"), "w", encoding="utf-8") as f:
            json.dump(results, f, indent=1)
    print(f"{sum(1 for r in results if not r['failed'])} pictures, {len(bad)} flows failed" + "".join(f"\n  failed: {b}" for b in bad))
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write(f"### Pictures, {a.phase}: {sum(1 for r in results if not r['failed'])}\n" + "".join(f"- failed: {r['lane']}/{r['flow']}: {r['failed'][:400]}\n" for r in results if r["failed"]))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
