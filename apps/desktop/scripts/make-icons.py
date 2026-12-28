"""Draws every Sassy Player icon: the app logo and one icon per file type.

Run it after changing a shape, a colour or the list of media extensions:

    python apps/desktop/scripts/make-icons.py

It needs Pillow and NumPy, and the Segoe UI font that comes with Windows.
"""

import functools
import io
import math
import re
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

NATIVE = Path(__file__).resolve().parent.parent / "native"
ICONS = NATIVE / "icons"
FONT = "C:/Windows/Fonts/segoeuib.ttf"
S = 1024
Y, X = np.mgrid[0:S, 0:S].astype(float)
WHITE = (255, 255, 255)


def rgb(text):
    return tuple(int(text[i : i + 2], 16) for i in (0, 2, 4))


def polygon(points, radius):
    """Coverage of a polygon with round corners, grown by `radius`."""
    distance = np.full((S, S), 1e9)
    inside = np.zeros((S, S), bool)
    for (x0, y0), (x1, y1) in zip(points, points[1:] + points[:1]):
        ex, ey = x1 - x0, y1 - y0
        t = np.clip(((X - x0) * ex + (Y - y0) * ey) / (ex * ex + ey * ey), 0, 1)
        distance = np.minimum(distance, np.hypot(X - x0 - ex * t, Y - y0 - ey * t))
        if ey:
            inside ^= ((y0 > Y) != (y1 > Y)) & (X < ex * (Y - y0) / ey + x0)
    return np.clip(0.5 - (np.where(inside, -distance, distance) - radius), 0, 1)


def triangle(cx, cy, reach):
    turns = (0, 2 * math.pi / 3, 4 * math.pi / 3)
    return [(cx + reach * math.cos(a), cy + reach * math.sin(a)) for a in turns]


def blend(base, colour, mask):
    colour = np.broadcast_to(np.asarray(colour, float), base.shape)
    return base + (colour - base) * mask[..., None]


def slope(stops, angle, length):
    along = ((X - S / 2) * math.cos(angle) + (Y - S / 2) * math.sin(angle)) / length + 0.5
    at = [p for p, _ in stops]
    return np.dstack([np.interp(along, at, [c[k] for _, c in stops]) for k in range(3)])


def glow(cx, cy, rx, ry):
    return np.clip(1 - np.hypot((X - cx) / rx, (Y - cy) / ry), 0, 1) ** 1.6


def blur(mask, radius):
    image = Image.fromarray((mask * 255).astype("uint8"))
    return np.asarray(image.filter(ImageFilter.GaussianBlur(radius)), float) / 255


def picture(colour, mask):
    pixels = np.dstack([np.clip(colour, 0, 255), mask * 255])
    return Image.fromarray(np.round(pixels).astype("uint8"), "RGBA")


def scaled(image, size):
    # Resize with the colour weighted by alpha, or edges turn grey.
    return image.convert("RGBa").resize((size, size), Image.LANCZOS).convert("RGBA")


def png(image):
    out = io.BytesIO()
    image.save(out, "PNG", optimize=True)
    return out.getvalue()


def save_ico(path, images):
    parts = [(image.width, png(image)) for image in images]
    offset = 6 + 16 * len(parts)
    head = struct.pack("<HHH", 0, 1, len(parts))
    for size, data in parts:
        head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    path.write_bytes(head + b"".join(data for _, data in parts))


# The logo: a play mark, cut in two by the curve of an S.
LOGO = [(0, rgb("FF6A5E")), (0.5, rgb("FF2929")), (1, rgb("CC0F1B"))]
SHADE = rgb("6E0010")
SQUIRCLE = 470
MARK = (462, 512, 264)
MARK_ROUND = 72
LOWER = 0.7
# Four curves, each starting where the last one ended.
CURVE = (
    (150, 480), (230, 640), (330, 680), (410, 610), (500, 530), (520, 400), (640, 392),
    (700, 388), (760, 400), (860, 430),
)  # fmt: skip
# Half the width of the cut and the size of the mark. Small icons need a wider cut.
BIG, MIDDLE, SMALL = (26, 1), (34, 1.05), (42, 1.1)


def curve():
    points = []
    for i in range(0, len(CURVE) - 1, 3):
        a, b, c, d = (np.array(p, float) for p in CURVE[i : i + 4])
        for t in np.linspace(0, 1, 9):
            at = (1 - t) ** 3 * a + 3 * (1 - t) ** 2 * t * b + 3 * (1 - t) * t * t * c + t**3 * d
            points.append((float(at[0]), float(at[1])))
    return points


@functools.cache
def marks(size):
    """The whole mark, then what is left of it above and below the cut."""
    gap, grow = size
    cx, cy, reach = MARK
    whole = polygon(triangle(cx, cy, reach * grow), MARK_ROUND)
    line = curve()
    away = np.full((S, S), 1e9)
    for (x0, y0), (x1, y1) in zip(line, line[1:]):
        ex, ey = x1 - x0, y1 - y0
        t = np.clip(((X - x0) * ex + (Y - y0) * ey) / (ex * ex + ey * ey + 1e-9), 0, 1)
        away = np.minimum(away, np.hypot(X - x0 - ex * t, Y - y0 - ey * t))
    kept = whole * np.clip(away - gap + 0.5, 0, 1)
    above = Y < np.interp(X[0], *zip(*line))
    return whole, kept * above, kept * ~above


def logo(size):
    side = (np.abs((X - 512) / SQUIRCLE) ** 5 + np.abs((Y - 512) / SQUIRCLE) ** 5) ** 0.2
    shape = np.clip((1 - side) * SQUIRCLE + 0.5, 0, 1)
    colour = slope(LOGO, math.radians(60), S * 0.95)
    colour = blend(colour, WHITE, glow(330, 100, 760, 520) * 0.24)
    whole, upper, lower = marks(size)
    colour = blend(colour, SHADE, np.roll(blur(whole, 30), 24, 0) * shape * (1 - whole) * 0.3)
    return picture(blend(blend(colour, WHITE, upper), WHITE, lower * LOWER), shape)


def play(size, cx, cy, scale):
    """The mark on its own, for the file icons."""
    _, upper, lower = marks(size)
    side = round(S * scale)
    mark = Image.fromarray((np.clip(upper + lower * LOWER, 0, 1) * 255).astype("uint8"))
    canvas = Image.new("L", (S, S))
    canvas.paste(mark.resize((side, side), Image.LANCZOS), (cx - side // 2, cy - side // 2))
    return np.asarray(canvas, float) / 255


def path(points):
    return "M" + " ".join(f"{x:.1f} {y:.1f}" for x, y in points) + "Z"


def squircle_path():
    points = []
    for step in range(120):
        a = step / 120 * 2 * math.pi
        c, s = math.cos(a), math.sin(a)
        points.append(
            (
                512 + math.copysign(abs(c) ** 0.4, c) * SQUIRCLE,
                512 + math.copysign(abs(s) ** 0.4, s) * SQUIRCLE,
            )
        )
    return path(points)


def rounded_path(points, radius):
    """Outline of a polygon grown by `radius` with round corners."""
    out = []
    for i, (x, y) in enumerate(points):
        px, py = points[i - 1]
        nx, ny = points[(i + 1) % len(points)]
        start = math.atan2(-(x - px), y - py)
        end = math.atan2(-(nx - x), ny - y)
        while end < start:
            end += 2 * math.pi
        for k in range(17):
            a = start + (end - start) * k / 16
            out.append((x + radius * math.cos(a), y + radius * math.sin(a)))
    return path(out)


def drawing(size, paint):
    """The logo as an SVG. A mask makes the cut, so it can also be a hole."""
    gap, grow = size
    cx, cy, reach = MARK
    mark = rounded_path(triangle(cx, cy, reach * grow), MARK_ROUND)
    line = curve()
    cut = path(line)[:-1]
    top = path([(line[0][0], 0)] + line + [(line[-1][0], 0)])
    bottom = path([(line[0][0], S)] + line + [(line[-1][0], S)])
    full = f'width="{S}" height="{S}"'
    stroke = f'fill="none" stroke-width="{gap * 2}" stroke-linecap="round" stroke-linejoin="round"'
    start = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {S} {S}">\n'
        "  <title>Sassy Player</title>\n  <defs>\n"
        f'    <clipPath id="mark"><path d="{mark}"/></clipPath>\n'
    )
    if not paint:
        # One colour. The mark is a hole.
        return (
            f'{start}    <mask id="hole" maskUnits="userSpaceOnUse" x="0" y="0" {full}>\n'
            f'      <rect {full} fill="#FFFFFF"/>\n      <g clip-path="url(#mark)">\n'
            f'        <path fill="#000000" d="{top}"/>\n'
            f'        <path fill="#4D4D4D" d="{bottom}"/>\n'
            f'        <path {stroke} stroke="#FFFFFF" d="{cut}"/>\n      </g>\n    </mask>\n  </defs>\n'
            f'  <path fill="#FF2929" mask="url(#hole)" d="{squircle_path()}"/>\n</svg>\n'
        )
    stops = "".join(
        f'<stop offset="{p}" stop-color="#{"%02X%02X%02X" % c}"/>' for p, c in LOGO
    )
    return (
        f'{start}    <linearGradient id="paint" gradientUnits="userSpaceOnUse" '
        f'x1="269" y1="91" x2="755" y2="933">{stops}</linearGradient>\n'
        f'    <mask id="cut" maskUnits="userSpaceOnUse" x="0" y="0" {full}>'
        f'<rect {full} fill="#FFFFFF"/><path {stroke} stroke="#000000" d="{cut}"/></mask>\n  </defs>\n'
        f'  <path fill="url(#paint)" d="{squircle_path()}"/>\n'
        '  <g mask="url(#cut)"><g clip-path="url(#mark)">\n'
        f'    <path fill="#FFFFFF" d="{top}"/>\n'
        f'    <path fill="#FFFFFF" fill-opacity="{LOWER}" d="{bottom}"/>\n'
        "  </g></g>\n</svg>\n"
    )


def save_logo():
    drawn = {size: logo(size) for size in (BIG, MIDDLE, SMALL)}
    at = lambda n: scaled(drawn[BIG if n >= 96 else MIDDLE if n >= 32 else SMALL], n)
    for name, size in (
        ("icon.png", 512),
        ("128x128@2x.png", 256),
        ("128x128.png", 128),
        ("32x32.png", 32),
    ):
        at(size).save(ICONS / name, optimize=True)
    save_ico(ICONS / "icon.ico", [at(n) for n in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
    drawn[BIG].save(ICONS / "icon.icns")
    # The app draws the last two itself and recolours them for a custom accent.
    for name, size, paint in (
        ("sassy-logo-transparent.svg", SMALL, False),
        ("sassy-icon.svg", BIG, True),
        ("sassy-icon-small.svg", SMALL, True),
    ):
        (ICONS / name).write_text(drawing(size, paint), encoding="utf-8", newline="\n")


# File types. Every family has its own colour; the name is on the icon too.
FAMILIES = {
    "mp4": ("FF6A5E", "D3121F", "mp4 m4v mp4v f4v"),
    "matroska": ("2ED3BE", "067F8C", "mkv mk3d webm"),
    "apple": ("A08BFF", "5B35D9", "mov qt"),
    "avi": ("5CB0FF", "1A5FE0", "avi divx"),
    "windows": ("4FD0F5", "0A7FB8", "wmv wm asf dvr-ms"),
    "mpeg": ("56D68A", "128A50", "mpg mpeg mpe m1v m2v mpv vob"),
    "camera": ("FFC83D", "DE8A00", "ts m2t m2ts mts trp tod dv mxf"),
    "phone": ("FF8DA3", "E0365F", "3gp 3g2 3gp2 3gpp"),
    "flash": ("FF9D3D", "E65600", "flv rm rmvb nsv roq"),
    "open": ("B6D84B", "658F0B", "ogv ogm nut"),
    "raw": ("93A1B8", "47546B", "h264 h265 hevc y4m"),
    "sound": ("F77FD0", "B3278F", None),
}
PAGE = (190, 62, 834, 962)
PAGE_ROUND = 92
FOLD = 214


def page():
    left, top, right, bottom = PAGE
    r = PAGE_ROUND
    # The top right corner is cut off for the fold.
    outline = [
        (left + r, top + r),
        (right - FOLD - r * 0.12, top + r),
        (right - r, top + FOLD + r * 0.12),
        (right - r, bottom - r),
        (left + r, bottom - r),
    ]
    body = polygon(outline, r)
    x0, y1 = right - FOLD + 14, top + FOLD - 14
    # Only the inner corner is round. The cut trims the other two.
    fold = polygon([(x0 + 54, -200), (x0 + 54, y1 - 54), (1300, y1 - 54), (1300, -200)], 54)
    return body, fold * body


def bars(cx, cy, scale):
    heights = (0.42, 0.8, 1, 0.62, 0.34)
    mask = np.zeros((S, S))
    for i, height in enumerate(heights):
        x = cx + (i - 2) * 74 * scale
        reach = 150 * height * scale - 22 * scale
        mask = np.maximum(mask, polygon([(x, cy - reach), (x, cy + reach)], 23 * scale))
    return mask


def label(text):
    image = Image.new("L", (S, S))
    draw = ImageDraw.Draw(image)
    size = 224
    while True:
        font = ImageFont.truetype(FONT, size)
        box = draw.textbbox((0, 0), text, font=font)
        if box[2] - box[0] <= 520:
            break
        size -= 4
    draw.text((512 - (box[0] + box[2]) / 2, 792 - (box[1] + box[3]) / 2), text, 255, font)
    return np.asarray(image, float) / 255


def extensions():
    source = (NATIVE / "src/media_paths/extensions.rs").read_text(encoding="utf-8")
    block = re.search(r"SUPPORTED_MEDIA_EXTENSIONS:[^=]+= &\[(.*?)\];", source, re.S)
    return re.findall(r'"([a-z0-9-]+)"', block[1])


def save_formats():
    folder = ICONS / "formats"
    folder.mkdir(exist_ok=True)
    body, fold = page()
    shadow = np.roll(blur(fold, 26), (16, -8), (0, 1)) * body * (1 - fold)
    video_mark = {True: play(MIDDLE, 540, 452, 0.62), False: play(SMALL, 545, 574, 0.8)}
    sound = {True: bars(512, 458, 0.98), False: bars(512, 578, 1.42)}
    papers = {}
    for name, (light, deep, _) in FAMILIES.items():
        light, deep = rgb(light), rgb(deep)
        colour = slope([(0, light), (1, deep)], math.radians(68), 980)
        colour = blend(colour, WHITE, glow(300, 60, 620, 460) * 0.24)
        colour = blend(colour, tuple(c * 0.45 for c in deep), shadow * 0.55)
        papers[name] = blend(colour, tuple(255 - (255 - c) * 0.42 for c in light), fold)
    family = {e: n for n, (_, _, list_) in FAMILIES.items() for e in (list_ or "").split()}
    video = set(re.findall(r'"([a-z0-9-]+)"', video_source()))
    names = extensions()
    if set(family) != video:
        sys.exit(f"Give these video types a colour: {sorted(set(family) ^ video)}")
    kept = set()
    plain = {}
    for name in names:
        kind = family.get(name, "sound")
        glyph = sound if kind == "sound" else video_mark
        if kind not in plain:
            plain[kind] = picture(blend(papers[kind], WHITE, glyph[False]), body)
        full = blend(papers[kind], WHITE, glyph[True])
        full = picture(blend(full, WHITE, label(name.upper())), body)
        images = [scaled(plain[kind], n) for n in (16, 20, 24, 32)]
        images += [scaled(full, n) for n in (48, 64, 96, 256)]
        save_ico(folder / f"{name}.ico", images)
        kept.add(f"{name}.ico")
    for old in folder.glob("*.ico"):
        if old.name not in kept:
            old.unlink()
    return names


def video_source():
    source = (NATIVE / "src/media_paths/extensions.rs").read_text(encoding="utf-8")
    return source.split("fn is_video_file", 1)[1]


if __name__ == "__main__":
    save_logo()
    print(f"Drew the logo and {len(save_formats())} file icons in {ICONS}")
