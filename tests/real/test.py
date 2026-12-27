"""Tests Typework with real windows, keys and clicks: python tests/real/test.py <typework.exe>

It waits until nobody has used the PC for a minute. All its windows stay on top, so that no click can
land on something else.
"""
import ctypes, json, os, subprocess, sys, tempfile, time
from ctypes import wintypes as w

u = ctypes.WinDLL("user32"); k = ctypes.WinDLL("kernel32")
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
k.OpenProcess.restype = w.HANDLE; u.FindWindowW.restype = u.GetForegroundWindow.restype = w.HWND
HERE = os.path.dirname(os.path.abspath(__file__)); DIR = tempfile.mkdtemp(prefix="typework-real-")
F8, F12, RESULTS = 0x77, 0x7B, []


class Last(ctypes.Structure): _fields_ = [("size", w.UINT), ("time", w.DWORD)]
def idle():
    last = Last(8, 0); u.GetLastInputInfo(ctypes.byref(last)); return (k.GetTickCount() - last.time & 0xFFFFFFFF) / 1000
def key(code, down=None):
    for up in ([0, 2] if down is None else [0 if down else 2]): u.keybd_event(code, u.MapVirtualKeyW(code, 0), up, 0); time.sleep(.03)
def click(x, y):
    u.SetCursorPos(int(x), int(y)); time.sleep(.05); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.15)
def find(title):
    end = time.time() + 15
    while time.time() < end:
        h = u.FindWindowW(None, title)
        if h and u.IsWindowVisible(h): return h
        time.sleep(.05)
    raise SystemExit("no window " + title)
def rect(h): r = w.RECT(); u.GetWindowRect(h, ctypes.byref(r)); return r
def front(h):
    r = rect(h); click(r.left + 200, r.top + 14)  # the title bar
    if u.GetForegroundWindow() != h: raise SystemExit("someone else is using the PC")
def check(name, good, detail=""): RESULTS.append(good); print("ok  " if good else "FAIL", name, "" if good else repr(detail), flush=True)
def until(test, seconds=5):
    end = time.time() + seconds
    while time.time() < end:
        if test(): return True
        time.sleep(.02)
    return False


class Target:
    def __init__(self, name, x):
        self.log = os.path.join(DIR, name + ".txt")
        self.process = subprocess.Popen(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", HERE + "/target.ps1", name, self.log, str(x)], creationflags=0x08000000)
        self.window = find(name)
    def text(self):
        try: return open(self.log, encoding="utf-8", newline="").read().replace("\r\n", "\n")
        except OSError: return ""
    def keys(self): return open(self.log + ".keys").read() if os.path.exists(self.log + ".keys") else ""


class App:
    def __init__(self, move=True, **settings):
        with open(DIR + "/settings.json", "w", encoding="utf-8") as f: json.dump(settings, f)
        self.process = subprocess.Popen([os.path.abspath(sys.argv[1])], env={**os.environ, "TYPEWORK_DIR": DIR})
        self.window = find("Typework test"); time.sleep(.6)
        if move: u.SetWindowPos(self.window, w.HWND(-1), 1000, 20, 0, 0, 0x11)  # on top, same size
        time.sleep(.2)
    def saved(self): return json.load(open(DIR + "/settings.json", encoding="utf-8"))
    def close(self): u.PostMessageW(self.window, 0x10, 0, 0); return self.process.wait(10)


def main():
    print("waiting until the PC is free", flush=True)
    if not until(lambda: idle() > 60, 540): raise SystemExit("the PC is in use")
    place = w.POINT(); u.GetCursorPos(ctypes.byref(place)); before = u.GetForegroundWindow()
    started = time.time(); a = b = app = None
    try:
        a, b = Target("Typework target A", 20), Target("Typework target B", 480)
        app = App(texts=["Één 😀 test", "", "two"], every=1, countdown=0, stop_after=3, speed=60, more=True)
        front(a.window); key(F12)
        full = "Één 😀 test\ntwo\nÉén 😀 test\n"
        check("types in turn, with Enter, and stops after 3", until(lambda: a.text() == full, 9), a.text())
        time.sleep(1.5); check("nothing after the end", a.text() == full, a.text())
        app.close()

        app = App(texts=["abcdefghijklmnopqrstuvwxyz"], every=1, countdown=0, speed=15, enter=False)
        front(a.window); key(F12); until(lambda: a.text().endswith("abcde"))
        front(b.window); time.sleep(.3); half = a.text(); time.sleep(1)
        check("pauses for another window", a.text() == half and b.text() == "", (a.text(), b.text()))
        front(a.window); check("goes on where it was", until(lambda: a.text().startswith(full + "abcdefghijklmnopqrstuvwxyz")), a.text())
        until(lambda: a.text().endswith("zabc")); u.ShowWindow(app.window, 6)
        key(F12); time.sleep(.2); stopped = a.text(); time.sleep(1.5)
        check("the key stops it, also while minimized", a.text() == stopped and not stopped.endswith("xyz"), a.text())
        key(F12); check("the key starts it while minimized", until(lambda: a.text() == stopped + "abc" or a.text().startswith(stopped + "abc")), a.text())
        key(F12); time.sleep(.2); check("other windows don't get the key", a.keys() == "", a.keys())
        app.close()

        app = App(texts=["x" * 400], every=1, countdown=2, speed=200, stop_after=1, enter=False)
        front(app.window); key(F12); time.sleep(.5); front(a.window); start = len(a.text())
        time.sleep(.7); check("nothing during the countdown", len(a.text()) == start, a.text())
        until(lambda: len(a.text()) > start); begin = time.time(); until(lambda: len(a.text()) >= start + 400); took = time.time() - begin
        time.sleep(.3); check(f"400 letters at 200 a second in {took:.2f} s, none lost", 1.8 < took < 2.4 and len(a.text()) == start + 400, len(a.text()) - start)
        app.close()

        app = App(texts=["hello"], every=1, countdown=0, stop_after=1, more=True)
        front(b.window); front(app.window); key(F12); time.sleep(1.2); old = a.text(), b.text(); check("waits while Typework is in front", (a.text(), b.text()) == old)
        u.ShowWindow(app.window, 6); time.sleep(1.5); check("minimizing doesn't choose the next window", (a.text(), b.text()) == old, (a.text(), b.text())); old = old[1]
        front(b.window); check("types where someone clicks", until(lambda: b.text() == old + "hello\n"), b.text())
        time.sleep(.3); u.ShowWindow(app.window, 9); time.sleep(.5)
        front(b.window); front(app.window); old = b.text(); key(F12); time.sleep(.5)
        key(0x12, True); key(9); key(0x12, False)
        check("types where someone switches with Alt+Tab", until(lambda: b.text() == old + "hello\n"), b.text()); time.sleep(.3)
        c = w.POINT(0, 0); u.ClientToScreen(app.window, ctypes.byref(c)); s = u.GetDpiForWindow(app.window) / 96

        front(app.window)
        # The place of the key button with one text, and with a message above the list.
        chosen = False
        for y in (565, 627, 550, 580):
            click(c.x + 360 * s, c.y + y * s); key(0x41); time.sleep(.1); key(F8)
            if until(lambda: app.saved().get("key") == F8, 1.2): chosen = True; break
        check("another key can be chosen, and is saved", chosen, app.saved())
        if chosen:
            front(b.window); old = b.text(); key(F12); time.sleep(.5); check("the old key is free again", b.keys() == "F12 " and b.text() == old, b.keys())
            key(F8); check("the new key starts", until(lambda: b.text() == old + "hello\n"), b.text())
        app.close()

        app = App(texts=["hello"], every=1, countdown=1, stop_after=1, more=True)
        front(app.window); u.SetWindowPos(app.window, w.HWND(-1), 1000, 20, 0, 0, 0x11)
        c = w.POINT(0, 0); u.ClientToScreen(app.window, ctypes.byref(c)); old = b.text()
        click(c.x + 360 * s, c.y + 565 * s); time.sleep(.3); u.ShowWindow(app.window, 6); time.sleep(.5)
        front(b.window); click(rect(b.window).left + 200, rect(b.window).bottom - 40)
        for x in "ABC": key(ord(x))
        check("typing works after minimizing while choosing a key", until(lambda: b.text() == old + "abc"), b.text())
        old = b.text(); front(a.window); key(F12); time.sleep(.75); front(b.window)  # the countdown is 1 s, and the click takes a moment
        check("a window that is clicked at the last moment gets every letter", until(lambda: b.text() == old + "hello\n"), b.text())
        # While the program stands still, Windows waits for its hook at every key, and drops it in the end.
        handle = k.OpenProcess(0x1F0FFF, False, app.process.pid); n = ctypes.WinDLL("ntdll")
        n.NtSuspendProcess(w.HANDLE(handle))
        try:
            for _ in range(14): key(0x7C)  # F13
        finally: n.NtResumeProcess(w.HANDLE(handle))
        time.sleep(10.5); old = b.text(); key(F12)
        check("the key works after the program was stuck", until(lambda: b.text() == old + "hello\n"), b.text())
        log = open(DIR + "/typework.log", encoding="utf-8").read()
        check("the log has the runs and not the texts", "A run starts" in log and "Finished" in log and "hello" not in log, log)
        app.close()

        app = App(move=False, texts=["hello"], more=True)
        r, free = rect(app.window), w.RECT(); u.SystemParametersInfoW(48, 0, ctypes.byref(free), 0)
        check("the window is above the taskbar", r.top >= free.top and r.bottom <= free.bottom + 12, (r.top, r.bottom, free.bottom))
        front(app.window); c = w.POINT(0, 0); u.ClientToScreen(app.window, ctypes.byref(c))
        click(c.x + 150 * s, c.y + 88 * s); key(ord("Z")); time.sleep(.1); u.ShowWindow(app.window, 6)
        check("saves while minimized, also a text that isn't added", until(lambda: app.saved().get("texts") == ["hello", "z"], 3), app.saved())
        app.close()

        app = App(texts=["abcdefghijklmnopqrstuvwxyz"], every=1, countdown=0, speed=10)
        front(b.window); key(F12); time.sleep(.6); u.PostMessageW(b.window, 0x10, 0, 0); time.sleep(.8)
        n = len(a.text()); front(a.window); time.sleep(1); check("ends when its window is closed", len(a.text()) == n, a.text())
        check("closes without an error", app.close() == 0)
    finally:
        for thing in (a, b, app):
            if thing and thing.process.poll() is None: thing.process.kill()
        u.SetCursorPos(place.x, place.y); u.SetForegroundWindow(before)
        print(f"{sum(RESULTS)} of {len(RESULTS)} in {time.time() - started:.0f} s; {DIR}")
    sys.exit(not all(RESULTS))


main()
