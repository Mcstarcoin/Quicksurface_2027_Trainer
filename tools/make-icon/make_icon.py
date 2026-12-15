"""Draw the qs-trainer app icon: a curved surface patch on a blue tile.

Writes assets/icon.png (512 px) and assets/icon.ico (16-256 px).
Usage: python3 tools/make-icon/make_icon.py [repo-root]
"""
import sys
from pathlib import Path
from PIL import Image, ImageDraw

S = 2048  # drawn large, scaled down for smooth edges
root = Path(sys.argv[1] if len(sys.argv) > 1 else ".")
out = root / "assets"
out.mkdir(exist_ok=True)

img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
# Vertical gradient tile, accent blue to a deeper blue.
grad = Image.new("RGBA", (S, S))
top, bot = (0x3A, 0x9B, 0xFF), (0x16, 0x4F, 0xB8)
gd = ImageDraw.Draw(grad)
for y in range(S):
    t = y / (S - 1)
    gd.line([(0, y), (S, y)], fill=tuple(int(a + (b - a) * t) for a, b in zip(top, bot)) + (255,))
mask = Image.new("L", (S, S), 0)
pad = int(S * 0.04)
ImageDraw.Draw(mask).rounded_rectangle([pad, pad, S - pad, S - pad], radius=int(S * 0.2), fill=255)
img.paste(grad, (0, 0), mask)
d = ImageDraw.Draw(img)


def patch(u, v):
    """A saddle-like surface patch in rough isometric view."""
    x = 0.22 + 0.56 * u + 0.08 * (v - 0.5)
    y = 0.30 + 0.40 * v - 0.10 * (u - 0.5) ** 2 * 4 * (1 - v) + 0.10 * ((u - 0.5) ** 2) * 4 * v
    return (x * S, y * S)


n, steps = 5, 60
w = int(S * 0.022)
white = (255, 255, 255, 255)
# Filled patch for a soft white sheen.
outline = [patch(i / steps, 0) for i in range(steps + 1)]
outline += [patch(1, j / steps) for j in range(steps + 1)]
outline += [patch(1 - i / steps, 1) for i in range(steps + 1)]
outline += [patch(0, 1 - j / steps) for j in range(steps + 1)]
sheen = Image.new("RGBA", (S, S), (0, 0, 0, 0))
ImageDraw.Draw(sheen).polygon(outline, fill=(255, 255, 255, 60))
img.alpha_composite(sheen)
for k in range(n + 1):
    t = k / n
    d.line([patch(t, j / steps) for j in range(steps + 1)], fill=white, width=w, joint="curve")
    d.line([patch(j / steps, t) for j in range(steps + 1)], fill=white, width=w, joint="curve")

# Green "done" badge, bottom right.
cx, cy, r = S * 0.74, S * 0.74, S * 0.16
d.ellipse([cx - r - w, cy - r - w, cx + r + w, cy + r + w], fill=white)
d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=(0x3D, 0xC1, 0x6B, 255))
d.line([(cx - r * 0.45, cy + r * 0.02), (cx - r * 0.1, cy + r * 0.38), (cx + r * 0.5, cy - r * 0.35)],
       fill=white, width=int(w * 2.2), joint="curve")

big = img.resize((512, 512), Image.LANCZOS)
big.save(out / "icon.png")
    img.resize((256, 256), Image.LANCZOS).save(out / "icon-256.png", optimize=True)
img.resize((256, 256), Image.LANCZOS).save(
    out / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
)
print("wrote", out / "icon.png", out / "icon.ico")
