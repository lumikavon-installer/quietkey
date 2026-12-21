"""Generate the application and installer icons from the KEY mark."""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

root = Path(__file__).resolve().parents[1] / "src-tauri" / "icons"
image = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
draw = ImageDraw.Draw(image)
draw.rounded_rectangle((8, 8, 504, 504), radius=112, fill="#2f55ce")
try:
    font = ImageFont.truetype("arialbd.ttf", 204)
except OSError:
    font = ImageFont.truetype("DejaVuSans-Bold.ttf", 204)
left, top, right, bottom = draw.textbbox((0, 0), "KEY", font=font)
draw.text((256 - (left + right) / 2, 256 - (top + bottom) / 2), "KEY", font=font, fill="white")
image.save(root / "icon.png")
for size in (32, 128, 256):
    image.resize((size, size), Image.Resampling.LANCZOS).save(root / f"{size}x{size}.png")
image.save(root / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
