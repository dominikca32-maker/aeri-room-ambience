"""Draws the room for what film.py recorded: python room.py <its folder> [rate]. Makes lamps.mkv and lamps.gif."""
import bisect, colorsys, json, os, subprocess, sys
from PIL import Image, ImageChops, ImageDraw, ImageEnhance, ImageFilter, ImageFont
work, rate = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 12
d = json.load(open(os.path.join(work, "sent.json"))); W, H = 960, 540
screen = lambda c: tuple(int((max(v, 0) / 255) ** (1 / 2.2) * 255) for v in c)  # LEDs are driven in linear light
mixed = lambda a, b, k: tuple(x + (y - x) * k for x, y in zip(a, b))
hsv = lambda hs: tuple(v * 255 for v in colorsys.hsv_to_rgb(hs[0] / 360, hs[1] / 100, 1))
times = [t for t, _ in d["strip"]]
def strip(t): return d["strip"][max(bisect.bisect_right(times, t) - 1, 0)][1]
def lamp(t):
    now = hsv(d["lamp0"])
    for at, hs, secs in d["lamp"]: now = mixed(now, hsv(hs), min(max((t - at) / secs, 0), 1))
    return now
tracks = []
for at, text, loop in d["panels"]:
    v = [int(x) for x in text.split()]; i, one = 1, {}
    for _ in range(v[0]):
        n, count = v[i], v[i + 1]; one[n] = [(v[i + 2 + 5 * j:i + 5 + 5 * j], v[i + 6 + 5 * j] / 10) for j in range(count)]; i += 2 + 5 * count
    tracks.append((at, loop, one))
def panel(n, t):
    now = tracks[0][2][n][0][0]
    for j, (at, loop, one) in enumerate(tracks):
        if t < at: break
        end = min(t, tracks[j + 1][0] if j + 1 < len(tracks) else 1e9); steps, x = one[n], at
        while True:
            for c, secs in steps:
                if end < x + secs: now = mixed(now, c, (end - x) / secs); break
                now, x = c, x + secs
            else:
                if loop: continue
            break
    return now
def tri(x, up, side=62, top=112):
    h = side * .866; x = 300 + (x - 70) / 46 * (side / 2 + 3); return [(x, top + h), (x + side, top + h), (x + side / 2, top)] if not up else [(x, top), (x + side, top), (x + side / 2, top + h)]
F = lambda s, b=False: ImageFont.truetype("C:/Windows/Fonts/" + ("seguisb" if b else "segoeui") + ".ttf", s)
room = Image.new("RGB", (W, H), (120, 116, 122)); r = ImageDraw.Draw(room)  # what the light falls on
r.rectangle((0, 420, W, H), fill=(86, 70, 62))
for y in (446, 478, 514): r.line((0, y, W, y), fill=(74, 60, 53), width=2)
r.rectangle((0, 414, W, 420), fill=(140, 136, 142))
r.rounded_rectangle((286, 226, 674, 236), 3, fill=(96, 74, 60))  # shelf
for x, w, h, c in ((306, 12, 40, (120, 70, 60)), (320, 10, 46, (70, 90, 110)), (332, 14, 36, (130, 120, 90)), (640, 16, 26, (110, 110, 116))): r.rectangle((x, 226 - h, x + w, 226), fill=c)
r.rounded_rectangle((250, 322, 690, 420), 22, fill=(92, 92, 108)); r.rounded_rectangle((226, 352, 290, 452), 18, fill=(104, 104, 122)); r.rounded_rectangle((650, 352, 714, 452), 18, fill=(104, 104, 122)); r.rounded_rectangle((276, 386, 664, 446), 14, fill=(112, 112, 130)); r.line((470, 390, 470, 442), fill=(90, 90, 106), width=2)
for x in (246, 684): r.rectangle((x, 450, x + 10, 470), fill=(60, 48, 42))
r.rectangle((826, 214, 832, 468), fill=(70, 70, 76)); r.ellipse((792, 460, 866, 476), fill=(62, 62, 68))
r.rectangle((92, 360, 188, 366), fill=(96, 74, 60)); r.rectangle((98, 366, 104, 466), fill=(80, 62, 50)); r.rectangle((176, 366, 182, 466), fill=(80, 62, 50))
small = {k: Image.open(os.path.join(work, k + ".png")).resize((84, 84), Image.LANCZOS) for k in ("dusk", "reef")}
S = 4; add = ImageChops.add
def picture(t):
    light = Image.new("RGB", (W // S, H // S), (13, 12, 16)); one = lambda: Image.new("RGB", light.size)
    def glow(shape, colour, blur, much):
        global_ = one(); shape(ImageDraw.Draw(global_), tuple(int(v * much) for v in colour)); return global_.filter(ImageFilter.GaussianBlur(blur / S))
    q = lambda *v: tuple(x / S for x in v)
    cs, cl, cp = screen(strip(t)), screen(lamp(t)), {n: screen(panel(n, t)) for n, *_ in d["tri"]}
    light = add(light, glow(lambda g, c: g.rectangle(q(290, 236, 670, 262), fill=c), cs, 26, 1.0)); light = add(light, glow(lambda g, c: g.rectangle(q(270, 236, 690, 330), fill=c), cs, 70, .55))
    light = add(light, glow(lambda g, c: g.ellipse(q(740, 60, 920, 320), fill=c), cl, 70, .85)); light = add(light, glow(lambda g, c: g.ellipse(q(700, 400, 960, 540), fill=c), cl, 60, .45))
    for n, x, up in d["tri"]: light = add(light, glow(lambda g, c: g.polygon([(a / S, b / S) for a, b in tri(x, up)], fill=c), cp[n], 34, .8))
    light = light.resize((W, H), Image.BICUBIC); im = ImageChops.multiply(room, light); im = add(im, im.point(lambda v: int(v * .7)))
    g = ImageDraw.Draw(im)
    for n, x, up in d["tri"]:
        pts = tri(x, up); cx, cy = sum(a for a, _ in pts) / 3, sum(b for _, b in pts) / 3
        g.polygon([(cx + (a - cx) * .95, cy + (b - cy) * .95) for a, b in pts], fill=tuple(int(v * .92 + 12) for v in cp[n]))
    g.rounded_rectangle((290, 236, 670, 240), 2, fill=tuple(min(255, int(v * .8 + 50)) for v in cs))
    shade = [(788, 214), (870, 214), (852, 140), (806, 140)]; g.polygon(shade, fill=tuple(int(v * .8 + 46) for v in cl))
    k = min(max((t - d["lead"]) / d["len"], 0), 1)
    c = Image.blend(small["dusk"], small["reef"], k); im.paste(c, (98, 268)); g.rectangle((96, 266, 183, 353), outline=(28, 28, 32), width=3); g.rectangle((134, 354, 146, 360), fill=(28, 28, 32))
    g.text((24, 18), "Paper Lanterns" if k < .5 else "Slow Current", font=F(20, True), fill=(235, 235, 240)); g.text((24, 44), "Playing" if k in (0, 1) else "Automix: mixing into the next song", font=F(14), fill=(170, 170, 180))
    if 0 < k < 1: g.rounded_rectangle((24, 68, 224, 72), 2, fill=(60, 60, 68)); g.rounded_rectangle((24, 68, 28 + 196 * k, 72), 2, fill=(200, 200, 210))
    for x, y, s in ((480, 88, "Wall panels"), (722, 232, "Shelf strip"), (829, 112, "Floor lamp")): g.text((x, y), s, font=F(12), fill=(150, 150, 160), anchor="mm")
    g.text((W - 16, H - 14), "Drawing. The colours are what the program sent to simulated lamps.", font=F(13), fill=(165, 160, 165), anchor="rs")
    return im
if __name__ == "__main__":
    total = d["lead"] + d["len"] + d["tail"]; out = os.path.join(work, "lamps")
    p = subprocess.Popen(["ffmpeg", "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(rate), "-i", "-", "-c:v", "libx264rgb", "-qp", "0", "-preset", "veryfast", out + ".mkv"], stdin=subprocess.PIPE)
    for i in range(int(total * rate)): p.stdin.write(picture(i / rate).tobytes())
    p.stdin.close(); p.wait()
    subprocess.run(["ffmpeg", "-y", "-v", "error", "-i", out + ".mkv", "-filter_complex", "split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=bayer:bayer_scale=5", out + ".gif"], check=True)
    [picture(t).save(os.path.join(work, f"room-{i}.png")) for i, t in enumerate((0, 4.2, 9.5))]; print(os.path.getsize(out + ".gif") / 1e6, "MB")
