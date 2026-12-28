"""Plays Aeri, Home Assistant, a Nanoleaf and a Magic Home controller on this PC and checks what
the program does with them. It runs on a desktop of its own, so nothing shows up on yours, and
no real lamp is touched.
Usage: python run.py <aeri-room-ambience.exe> <empty working folder> [picture of the setup window.bmp]"""
import ctypes, http.server, json, os, shutil, socket, struct, sys, threading, time, zlib
from ctypes import wintypes as wt
exe, work = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
shot = sys.argv[3] if len(sys.argv) > 3 else None
os.makedirs(work, exist_ok=True)
assert not os.listdir(work), "the working folder has to be empty"
run = shutil.copy(exe, work)
HERE, TOKEN = "127.0.0.1", "test-token"
u, k = ctypes.WinDLL("user32", use_last_error=True), ctypes.WinDLL("kernel32", use_last_error=True)
u.CreateDesktopW.restype = u.FindWindowW.restype = u.GetDlgItem.restype = wt.HANDLE
u.CreateDesktopW.argtypes = [wt.LPCWSTR, wt.LPCWSTR, ctypes.c_void_p, wt.DWORD, wt.DWORD, ctypes.c_void_p]
u.SetThreadDesktop.argtypes = [wt.HANDLE]
u.FindWindowW.argtypes = [wt.LPCWSTR, wt.LPCWSTR]
u.GetDlgItem.argtypes = [wt.HWND, ctypes.c_int]
u.PostMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
SetText = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, wt.HWND, wt.UINT, wt.WPARAM, wt.LPCWSTR)(("SendMessageW", u))
desk = u.CreateDesktopW("AmbienceTest", None, None, 0, 0x10000000, None)
assert desk and u.SetThreadDesktop(desk), ctypes.get_last_error()

class Startup(ctypes.Structure):
    _fields_ = [("cb", wt.DWORD), ("r", wt.LPWSTR), ("desktop", wt.LPWSTR), ("rest", ctypes.c_byte * 88)]
class Process(ctypes.Structure):
    _fields_ = [("process", wt.HANDLE), ("thread", wt.HANDLE), ("pid", wt.DWORD), ("tid", wt.DWORD)]
os.environ.update(AERI_PORT="26598", AMBIENCE_NET=HERE)
def start(*args):
    s, p = Startup(cb=ctypes.sizeof(Startup), desktop="AmbienceTest"), Process()
    line = ctypes.create_unicode_buffer(" ".join([f'"{run}"', *args]))
    assert k.CreateProcessW(None, line, None, None, False, 0, None, None, ctypes.byref(s), ctypes.byref(p)), ctypes.get_last_error()
    return p.process
def ended(process, ms=8000):
    code = wt.DWORD(999)
    k.WaitForSingleObject(wt.HANDLE(process), ms); k.GetExitCodeProcess(wt.HANDLE(process), ctypes.byref(code))
    return code.value
def switch(word): return ended(start("--switch", word))
def until(what, seconds=8):
    end = time.time() + seconds
    while time.time() < end:
        if v := what(): return v
        time.sleep(0.05)
    return what()
bad = 0
def check(what, ok, seen=""):
    global bad
    bad += not ok
    print("ok    " if ok else "WRONG ", what, seen, flush=True)

# ---- Home Assistant, two lights and one without colours; the Nanoleaf
WHITE = dict(supported_color_modes=["color_temp", "hs"], color_mode="color_temp", color_temp_kelvin=2700, hs_color=[28, 65], brightness=200)
ha = {"light.sofa": dict(state="on", attributes=dict(WHITE, friendly_name="Sofa")), "light.shelf": dict(state="off", attributes=dict(WHITE, friendly_name="Shelf")),
      "light.plain": dict(state="on", attributes=dict(supported_color_modes=["brightness"], friendly_name="Plain"))}
leaf = dict(on={"value": True}, brightness={"value": 80}, colorMode="effect", hue={"value": 0}, sat={"value": 0}, ct={"value": 4000})
leaf_effect, leaf_written, leaf_open, calls, called, writes = "Forest", None, False, [], [], []
class Web(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def answer(self, status, what=None):
        body = json.dumps(what).encode() if what is not None else b""
        self.send_response(status); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def body(self): return json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"null")
class Home(Web):
    def ok(self):
        good = self.headers.get("Authorization") == "Bearer " + TOKEN
        if not good: self.answer(401, {})
        return good
    def do_GET(self):
        if not self.ok(): return
        if self.path == "/api/": self.answer(200, {"message": "API running."})
        elif self.path == "/api/states": self.answer(200, [dict(v, entity_id=i) for i, v in ha.items()])
        else: self.answer(200, ha[self.path.split("/")[-1]])
    def do_POST(self):
        call = self.body()
        if not self.ok(): return
        calls.append(call); called.append(time.time()); a = ha[call["entity_id"]]["attributes"]; ha[call["entity_id"]]["state"] = "on"
        if "hs_color" in call: a.update(hs_color=call["hs_color"], color_mode="hs")
        if "color_temp_kelvin" in call: a.update(color_temp_kelvin=call["color_temp_kelvin"], color_mode="color_temp")
        if "brightness_pct" in call: a["brightness"] = round(call["brightness_pct"] * 2.55)
        if "brightness" in call: a["brightness"] = call["brightness"]
        self.answer(200, [])
class Leaf(Web):
    def do_POST(self):
        self.answer(200, {"auth_token": "leaf-key"}) if leaf_open and self.path == "/api/v1/new" else self.answer(403)
    def do_GET(self):
        path = self.path.removeprefix("/api/v1/leaf-key")
        if path == self.path: return self.answer(401)
        self.answer(200, {"/state": leaf, "/state/on": leaf["on"], "/effects/select": leaf_effect, "/panelLayout/layout": dict(numPanels=3, positionData=[dict(panelId=i, x=100 * i, y=0, o=0, shapeType=0) for i in (1, 2, 3)])}[path])
    def do_PUT(self):
        global leaf_effect, leaf_written
        body = self.body()
        if self.path.endswith("/effects"):
            leaf["colorMode"] = "effect"
            if "select" in body: leaf_effect = body["select"]
            else: leaf_effect, leaf_written = "*Dynamic*", body["write"]; writes.append((time.time(), body["write"]))
        else:
            for key, v in body.items(): leaf[key] = {"value": v["value"]}
            if "hue" in body: leaf["colorMode"], leaf_effect = "hs", "*Solid*"
        self.answer(204)
for port, what in ((8199, Home), (16021, Leaf)):
    threading.Thread(target=http.server.ThreadingHTTPServer((HERE, port), what).serve_forever, daemon=True).start()

# ---- Magic Home, and the search for both
strip = [0x81, 0x33, 0x23, 0x61, 0x23, 0x17, 240, 200, 120, 0, 8, 0, 0, 0]
kept, seen_colours = [], []
def controller(c):
    try:
        while head := c.recv(1):
            n = {0x81: 3, 0x31: 7, 0x41: 7, 0x61: 4}[head[0]]
            m = head + c.recv(n, socket.MSG_WAITALL)
            assert sum(m[:-1]) & 255 == m[-1], "checksum"
            if m[0] == 0x81: c.sendall(bytes(strip))
            elif m[0] in (0x31, 0x41):
                strip[3], strip[6:9] = (0x61 if m[0] == 0x31 else 0x62), m[1:4]; seen_colours.append(tuple(m[1:4]))
                if m[0] == 0x31: kept.append(tuple(m[1:4]))
    except OSError: pass
def serve_strip(s=socket.create_server((HERE, 5577))):
    while True: threading.Thread(target=controller, args=(s.accept()[0],), daemon=True).start()
def udp(port, answer):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); s.bind((HERE, port))
    def serve():
        while True:
            try: m, who = s.recvfrom(2000)
            except OSError: continue
            if a := answer(m): s.sendto(a, who)
    threading.Thread(target=serve, daemon=True).start()
threading.Thread(target=serve_strip, daemon=True).start()
udp(48899, lambda m: b"127.0.0.1,AABBCCDDEEFF,AK001-ZJ2101" if m == b"HF-A11ASSISTHREAD" else None)
name = b"Light Panels 00:00:01"
udp(5353, lambda m: m[:2] + b"\x84\0\0\1\0\1\0\0\0\0" + m[12:] + b"\xc0\x0c\0\x0c\0\1\0\0\0\x09" + struct.pack(">H", len(name) + 3) + bytes([len(name)]) + name + b"\xc0\x0c" if b"_nanoleafapi" in m else None)

# ---- Aeri
def png(path, left, right):
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 64, 64, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress((b"\0" + bytes(left) * 32 + bytes(right) * 32) * 64)) + chunk(b"IEND", b""))
for song, l, r in (("red", (200, 30, 30), (200, 30, 30)), ("blue", (30, 50, 200), (30, 50, 200)), ("two", (200, 30, 30), (30, 50, 200)), ("white", (250,) * 3, (250,) * 3)):
    png(os.path.join(work, song + ".png"), l, r)
srv, con = socket.create_server((HERE, 26598)), None
srv.settimeout(12)
def accept():
    global con
    con, _ = srv.accept(); con.recv(4096)
    con.sendall(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n")
def say(song, playing=True):
    m = json.dumps(dict(id=song, title=song, artist="Test", cover_url=song and "file:///" + os.path.join(work, song + ".png").replace("\\", "/"), playing=playing)).encode()
    con.sendall(b"\x81" + (bytes([len(m)]) if len(m) < 126 else b"\x7e" + struct.pack(">H", len(m))) + m)
def mix(a=None, b=None, wait=0, length=0):
    m = json.dumps(dict(mix=a and {"from": a, "id": b, "title": b, "artist": "Test", "cover_url": "file:///" + os.path.join(work, b + ".png").replace("\\", "/"), "look": "stack", "in": wait, "len": length, "swap": length / 2}), separators=(",", ":")).encode()
    con.sendall(b"\x81" + (bytes([len(m)]) if len(m) < 126 else b"\x7e" + struct.pack(">H", len(m))) + m)
def picture(hwnd, path):
    from PIL import Image
    g = ctypes.WinDLL("gdi32")
    for f in (u.GetDC, g.CreateCompatibleDC, g.CreateCompatibleBitmap, g.SelectObject): f.restype = wt.HANDLE
    r = wt.RECT(); u.GetWindowRect(wt.HWND(hwnd), ctypes.byref(r)); w, h = r.right - r.left, r.bottom - r.top
    screen = u.GetDC(None); dc = g.CreateCompatibleDC(wt.HANDLE(screen)); bm = g.CreateCompatibleBitmap(wt.HANDLE(screen), w, h); g.SelectObject(wt.HANDLE(dc), wt.HANDLE(bm))
    u.RedrawWindow(wt.HWND(hwnd), None, None, 0x185); time.sleep(0.5)
    u.PrintWindow(wt.HWND(hwnd), wt.HANDLE(dc), 0)
    head = struct.pack("<IiiHHIIiiII", 40, w, -h, 1, 32, 0, 0, 0, 0, 0, 0); buf = ctypes.create_string_buffer(w * h * 4)
    g.GetDIBits(wt.HANDLE(dc), wt.HANDLE(bm), 0, h, buf, ctypes.create_string_buffer(head), 0)
    Image.frombuffer("RGB", (w, h), buf.raw, "raw", "BGRX").save(path)

red, blue = (lambda c: c[0] > 3 * c[2]), (lambda c: c[2] > 3 * c[0])
sofa = lambda: ha["light.sofa"]["attributes"]
STRIP, LEAF = "magichome.AABBCCDDEEFF", "nanoleaf.LightPanels000001"
files = lambda: {f for f in os.listdir(work) if not f.endswith((".png", ".exe"))}
read = lambda f: open(os.path.join(work, f), encoding="utf8").read()
def panels():
    """Each panel's first colour, from "3 <id> 8 <r g b w time> ..."."""
    v = [int(x) for x in leaf_written["animData"].split()]
    return {v[1 + i * 42]: v[3 + i * 42:6 + i * 42] for i in range(v[0])}
main = lambda: u.FindWindowW("AeriRoomAmbience", None)
box = lambda: u.FindWindowW("#32770", "Aeri Room Ambience")
p = start()
try:
    accept(); say("red")
    check("starts", until(main) and files() <= {"aeri-room-ambience.ini", "aeri-room-ambience.log"}, files())
    u.PostMessageW(main(), 0x8000 + 4, 4, 0)
    setup = until(lambda: u.FindWindowW("AeriRoomAmbienceSetup", None)); check("setup window", bool(setup)); time.sleep(0.4)
    if shot: time.sleep(1); picture(setup, shot)
    SetText(u.GetDlgItem(setup, 10), 0xC, 0, f"{HERE}:8199/"); SetText(u.GetDlgItem(setup, 11), 0xC, 0, "wrong")
    u.PostMessageW(setup, 0x111, 1, 0); b = until(box); check("a wrong token is refused", bool(b) and "home-assistant.dat" not in files())
    u.PostMessageW(b, 0x10, 0, 0); until(lambda: not box())
    SetText(u.GetDlgItem(setup, 11), 0xC, 0, " " + TOKEN + " "); u.PostMessageW(setup, 0x111, 1, 0)
    check("the right one is taken and the search runs", bool(until(lambda: "lamps.txt" in files(), 12)))
    found = read("lamps.txt"); check("lamps found, only those with colours", found.count("=") == 4 and all(i in found for i in (STRIP, LEAF, "light.sofa", "light.shelf")), found.split("\n"))
    check("the token is not readable", all(TOKEN.encode() not in open(os.path.join(work, f), "rb").read() for f in files()))
    check("nothing is touched before it's chosen", not calls and not seen_colours and leaf_effect == "Forest")

    check("--switch", (switch("gradient"), switch("nonsense"), switch(STRIP), switch("SOFA"), switch("light.shelf")) == (0, 2, 0, 0, 0))
    until(lambda: calls and red(strip[6:9]) and strip[6] == 144)
    check("one colour: strip and light red, at 60 %", red(strip[6:9]) and strip[6] == 144 and sofa()["hs_color"][0] in (0, 360) and sofa()["brightness"] in range(118, 123), (strip[6:9], calls))
    check("a light that's off stays off", ha["light.shelf"]["state"] == "off")
    say("blue"); until(lambda: blue(strip[6:9]) and strip[8] == 144 and sofa()["hs_color"][0] > 200); check("next song: blue", blue(strip[6:9]) and 210 < sofa()["hs_color"][0] < 250, (strip[6:9], sofa()["hs_color"]))
    for s in ("red", "blue", "red", "blue", "red"): say(s); time.sleep(0.1)
    until(lambda: red(strip[6:9]) and strip[6] == 144); time.sleep(0.5); check("skipped quickly: the last one stays", red(strip[6:9]) and sofa()["hs_color"][0] in (0, 360))

    switch(LEAF); b = until(box); check("the Nanoleaf asks for its button", bool(b))
    leaf_open = True; u.PostMessageW(b, 0x111, 1, 0); until(lambda: leaf["colorMode"] == "hs")
    check("paired: red, 60 % of its 80", leaf["colorMode"] == "hs" and leaf["hue"]["value"] in (0, 360) and leaf["brightness"]["value"] == 48, leaf)
    say("two"); switch("gradient"); until(lambda: leaf_written and blue(panels()[3])); first = panels()
    check("gradient: panels left red, right blue", len(first) == 3 and red(first[1]) and blue(first[3]), first)
    time.sleep(2); seen_colours.clear(); time.sleep(14); moved = len(set(seen_colours)); check("the strip wanders", moved > 10, moved)
    say("two", False); time.sleep(0.5); seen_colours.clear(); time.sleep(1.5); check("pause: it stands still", not seen_colours, len(seen_colours))

    def fresh(): calls.clear(); called.clear(); writes.clear(); seen_colours.clear()
    say("red"); time.sleep(6); fresh(); t0 = time.time(); mix("red", "blue", 3, 8); say("blue"); time.sleep(2.7)
    check("a mix is announced: they stay red", red(strip[6:9]) and not calls and not writes, (strip[6:9], calls))
    time.sleep(4.3); mid = strip[6:9]; check("half way: in between", mid[0] > 25 and mid[2] > 25, mid); time.sleep(5.5); check("then blue", blue(strip[6:9]), strip[6:9])
    check("Home Assistant: once, over the whole mix", len(calls) == 1 and 2.8 < called[0] - t0 < 4.5 and 7 < calls[0]["transition"] <= 8.1, calls)
    check("Nanoleaf: once slowly there, then the gradient", [w["loop"] for _, w in writes] == [False, True] and int(writes[0][1]["animData"].split()[7]) >= 70 and 6.5 < writes[1][0] - writes[0][0] < 10, [(round(t - t0, 1), w["loop"]) for t, w in writes])
    most = max(max(abs(a - b) for a, b in zip(x, y)) for x, y in zip(seen_colours, seen_colours[1:])); check("the strip doesn't jump", most <= 12, most)
    fresh(); mix("blue", "red", 2, 8); time.sleep(1); mix(); time.sleep(2.5); check("called off before it: still blue", blue(strip[6:9]) and not calls, (strip[6:9], calls))
    mix("blue", "red", 0.3, 12); time.sleep(3); mix(); time.sleep(6); check("called off half way: back to blue", blue(strip[6:9]) and len(calls) == 2, (strip[6:9], len(calls)))
    fresh(); mix("blue", "red", 0.3, 3); time.sleep(4); mix("red", "blue", 200, 8); say("red"); time.sleep(3); check("the one after it is announced: red stays", red(strip[6:9]) and len(calls) == 1, (strip[6:9], len(calls)))
    say("blue"); mix(); time.sleep(4); check("skipped on from there", len(calls) == 2 and blue(strip[6:9]), (strip[6:9], len(calls)))
    say("white"); time.sleep(2.5); check("a white cover becomes warm light", strip[6] > 2 * strip[8] and 10 < sofa()["hs_color"][0] < 45, (strip[6:9], sofa()["hs_color"]))
    strip[2] = 0x24; seen_colours.clear(); say("red"); time.sleep(2); check("turned off by hand: left alone", not seen_colours); strip[2] = 0x23

    say("blue"); time.sleep(2.5); check("nothing written to the strip's memory", not kept, kept)
    k.TerminateProcess(wt.HANDLE(p), 9); con.close(); time.sleep(0.5); check("killed: what was before is on disk", "lamps-before.json" in files())
    p = start(); until(lambda: "lamps-before.json" not in files(), 10)
    back = lambda: (kept[-1:], sofa()["color_mode"], sofa()["color_temp_kelvin"], sofa()["brightness"], leaf_effect, leaf["brightness"]["value"])
    want = ([(240, 200, 120)], "color_temp", 2700, 200, "Forest", 80)
    check("started again without Aeri: every lamp as before", back() == want, back())
    accept(); say("red"); until(lambda: leaf_effect == "*Dynamic*" and red(strip[6:9])); time.sleep(1.5); kept.clear()
    check("Aeri is back: they follow again", leaf_effect == "*Dynamic*" and red(strip[6:9]))
    switch(STRIP); until(lambda: kept); check("one switched off: only that one is given back", kept == [(240, 200, 120)] and leaf_effect == "*Dynamic*", kept)
    end = start("--exit"); code = ended(p); check("exit: the rest too", code == 0 and back()[1:] == want[1:] and "lamps-before.json" not in files(), (code, back()))
    log = read("aeri-room-ambience.log") if "aeri-room-ambience.log" in files() else ""
    check("no key in the log", "leaf-key" not in log and TOKEN not in log); print(log)
except OSError as e: check("still running", False, (e, hex(ended(p, 0))))
finally:
    if ended(p, 0) == 259: k.TerminateProcess(wt.HANDLE(p), 9)
print("all well" if not bad else f"{bad} wrong"); sys.exit(bad)
