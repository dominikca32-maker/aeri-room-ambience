"""Draws a room whose lamps show what the program sends to the played ones, while two made-up songs
are mixed, and the lamp menu with made-up names. Needs Pillow and ffmpeg; no real lamp is touched.
Usage: python film.py <aeri-room-ambience.exe> <empty working folder>"""
import os, sys, math, subprocess, time, threading, ctypes, colorsys
sys.argv = sys.argv[:3]
source = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "run.py"), encoding="utf8").read()
exec(source[:source.index("p = start()\n")])
from PIL import Image, ImageDraw, ImageFilter, ImageFont, ImageChops
os.environ["AERI_ENGLISH"] = "1"
# Panels in a zigzag of triangles: number, place, which way up.
SIDE = 92; TRI = [(i + 1, 70 + i * SIDE / 2, i % 2) for i in range(9)]
def layout(self):
    path = self.path.removeprefix("/api/v1/leaf-key")
    self.answer(200, {"/state": leaf, "/state/on": leaf["on"], "/effects/select": leaf_effect, "/panelLayout/layout": dict(positionData=[dict(panelId=i, x=x, y=20 * up, o=0, shapeType=0) for i, x, up in TRI])}[path])
Leaf.do_GET = layout
sent, plan = [], []
def put(self):
    global leaf_effect
    b = self.body()
    if "write" in b: leaf_effect = "*Dynamic*"; plan.append((time.time(), b["write"]))
    self.answer(204)
Leaf.do_PUT = put
W, H = 960, 540
def cover(kind):
    n = 256; im = Image.new("RGB", (n, n)); d = ImageDraw.Draw(im); mixed = lambda a, b, k: tuple(round(x + (y - x) * k) for x, y in zip(a, b))
    if kind == "dusk":
        for y in range(n): d.line((0, y, n, y), mixed((38, 20, 92), (255, 128, 74), (y / n) ** 1.3))
        d.ellipse((90, 90, 166, 166), fill=(255, 214, 140))
        for i, c in enumerate(((96, 34, 96), (58, 22, 74), (26, 12, 44))): d.polygon([(0, n)] + [(x, 175 + i * 24 + 12 * math.sin(x / (28 + 12 * i) + i * 2)) for x in range(0, n + 8, 4)] + [(n, n)], fill=c)
    else:
        im.paste((6, 40, 66), (0, 0, n, n))
        for i in range(11): r = 14 * (11 - i); d.ellipse((128 - r, 140 - r, 128 + r, 140 + r), fill=mixed((8, 58, 92), (70, 235, 190), i / 10))
    im.save(os.path.join(work, kind + ".png")); return im
covers = {k: cover(k) for k in ("dusk", "reef")}
open(os.path.join(work, "lamps.txt"), "w").write(f"{LEAF} = Wall panels\n{STRIP} = Shelf strip\nlight.sofa = Floor lamp\nlight.shelf = Kitchen\n")
open(os.path.join(work, "aeri-room-ambience.ini"), "w").write(f"on=1\ngradient=1\nbrightness=100\nlamps={LEAF},{STRIP},light.sofa\n")
class Blob(ctypes.Structure): _fields_ = [("n", wt.DWORD), ("p", ctypes.POINTER(ctypes.c_char))]
p = start(); accept()
until(main); u.PostMessageW(main(), 0x8000 + 4, 4, 0); setup = until(lambda: u.FindWindowW("AeriRoomAmbienceSetup", None)); time.sleep(.3)
SetText(u.GetDlgItem(setup, 10), 0xC, 0, f"{HERE}:8199/"); SetText(u.GetDlgItem(setup, 11), 0xC, 0, TOKEN); u.PostMessageW(setup, 0x111, 1, 0); time.sleep(1.5)
leaf_open = True; switch(LEAF); switch(LEAF); b = until(box); u.PostMessageW(b, 0x111, 1, 0); time.sleep(6)
say("dusk"); time.sleep(6)
LEAD, LEN, TAIL = 1.2, 6.0, 2.8
def snap(): return tuple(strip[6:9]), dict(sofa()), time.time()
t0 = time.time(); strips_at = [(0, tuple(strip[6:9]))]; seen_colours.clear(); calls.clear(); called_at = []
mix_at = t0 + LEAD
threading.Thread(target=lambda: (mix("dusk", "reef", LEAD, LEN), say("reef")), daemon=True).start()
lamp_before = sofa()["hs_color"]; n_calls = 0; lamp_plan = []
while time.time() < t0 + LEAD + LEN + TAIL:
    t = time.time() - t0; strips_at.append((t, tuple(strip[6:9])))
    if len(calls) > n_calls: n_calls = len(calls); lamp_plan.append((t, calls[-1]["hs_color"], calls[-1]["transition"]))
    time.sleep(.01)
plan_rel = [(t - t0, w) for t, w in plan]
# ---- the menu: opened beside the clock of the hidden desktop
def menu_picture():
    u.PostMessageW(main(), 0x8000 + 2, 1, 0x0202); m = until(lambda: u.FindWindowW("#32768", None)); time.sleep(.4); u.PostMessageW(main(), 0x0100, 0x28, 0)
    return m
try:
    m = menu_picture(); print("menu", bool(m))
    if m: picture(m, os.path.join(work, "menu-main.png")); u.PostMessageW(main(), 0x0100, 0x28, 0); time.sleep(.3); u.PostMessageW(main(), 0x0100, 0x27, 0); time.sleep(.8)
    u.FindWindowExW.restype = wt.HANDLE; u.FindWindowExW.argtypes = [wt.HWND, wt.HWND, wt.LPCWSTR, wt.LPCWSTR]; parts, h = [], None
    while h := u.FindWindowExW(None, h, "#32768", None):
        r = wt.RECT(); u.GetWindowRect(wt.HWND(h), ctypes.byref(r)); f = os.path.join(work, f"menu-{len(parts)}.png"); picture(h, f); parts.append((r.left, r.top, r.right, r.bottom, Image.open(f).convert("RGB")))
    x0, y0, x1, y1 = (f(q[i] for q in parts) for i, f in enumerate((min, min, max, max)))
    sheet = Image.new("RGB", (x1 - x0 + 40, y1 - y0 + 40), (58, 62, 84))
    for q in reversed(parts): sheet.paste(q[4], (q[0] - x0 + 20, q[1] - y0 + 20))
    sheet.save(os.path.join(work, "menu.png")); print("menu parts", len(parts))
finally: k.TerminateProcess(wt.HANDLE(p), 0)
json.dump(dict(strip=strips_at, lamp0=lamp_before, lamp=lamp_plan, panels=[(t, w["animData"], w["loop"]) for t, w in plan_rel], lead=LEAD, len=LEN, tail=TAIL, tri=TRI), open(os.path.join(work, "sent.json"), "w"))
print("recorded", len(strips_at), lamp_before, lamp_plan, [(round(t, 1), w["loop"]) for t, w in plan_rel])
