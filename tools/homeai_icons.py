"""HomeAI icons: an ink disc with a house cut out and the blue dot inside it.
Draws every icon file the desktop app, the phone app and the web page use.
Run from the repository root: python tools/homeai_icons.py"""
import glob, os
from PIL import Image, ImageDraw

INK, PAPER, BLUE = (26, 23, 20, 255), (250, 246, 236, 255), (90, 168, 226, 255)
HOUSE = [(32, 15), (49, 30.5), (44.5, 30.5), (44.5, 47), (19.5, 47), (19.5, 30.5), (15, 30.5)]
DOT = (32, 38.5, 4.2)
SS = 4  # supersampling


def mark(d, ox, oy, k, ink, hole, dot):
    """The mark on a 64 grid, scaled by k and moved to (ox, oy)."""
    p = lambda x, y: (ox + x * k, oy + y * k)
    d.ellipse([p(5, 5), p(59, 59)], fill=ink)
    d.polygon([p(x, y) for x, y in HOUSE], fill=hole)
    cx, cy, r = DOT
    d.ellipse([p(cx - r, cy - r), p(cx + r, cy + r)], fill=dot)


def icon(size, kind):
    n = size * SS
    im = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    if kind == "tile":  # rounded paper tile, clear corners
        m = n * 0.06
        d.rounded_rectangle([m, m, n - m, n - m], radius=n * 0.2, fill=PAPER)
        k = n * 0.70 / 54
    elif kind == "full":  # paper to the edges
        d.rectangle([0, 0, n, n], fill=PAPER)
        k = n * 0.66 / 54
    elif kind == "round":  # paper disc
        d.ellipse([0, 0, n - 1, n - 1], fill=PAPER)
        k = n * 0.70 / 54
    elif kind == "fore":  # Android adaptive foreground: mark in the safe middle
        k = n * 0.44 / 54
    elif kind == "tray":  # only alpha counts
        k = n * 0.94 / 54
        mark(d, n / 2 - 32 * k, n / 2 - 32 * k, k, (0, 0, 0, 255), (0, 0, 0, 0), (0, 0, 0, 255))
        return im.resize((size, size), Image.LANCZOS)
    o = n / 2 - 32 * k
    mark(d, o, o, k, INK, PAPER, BLUE)
    return im.resize((size, size), Image.LANCZOS)


def save_png(path, kind, rgb=False):
    size = Image.open(path).size[0]
    im = icon(size, kind)
    (im.convert("RGB") if rgb else im).save(path)


def main():
    desk, mob, res = "desktop/src-tauri/icons", "mobile/src-tauri/icons", "mobile/src-tauri/gen/android/app/src/main/res"
    for f in glob.glob(f"{desk}/*.png"):
        save_png(f, "tray" if f.endswith("tray-icon.png") else "tile")
    for f in glob.glob(f"{mob}/*.png"):
        save_png(f, "full")
    sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (256, 256)]
    icon(256, "tile").save(f"{desk}/icon.ico", sizes=sizes)
    icon(256, "full").save(f"{mob}/icon.ico", sizes=sizes)
    for f in glob.glob(f"{mob}/android/**/*.png", recursive=True) + glob.glob(f"{res}/mipmap-*/*.png"):
        name = os.path.basename(f)
        save_png(f, "fore" if "foreground" in name else "round" if "round" in name else "tile")
    save_png("web/public/favicon.png", "tile")
    save_png("web/public/apple-touch-icon.png", "full", rgb=True)
    for f in glob.glob("web/public/[0-9]*.png"):
        save_png(f, "tile")
    icon(512, "tile").save("release/homeai-icon-preview.png")


if __name__ == "__main__":
    main()
