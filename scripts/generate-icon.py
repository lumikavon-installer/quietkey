"""Generate the application and installer icons from the same KEY mark."""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

root = Path(__file__).resolve().parents[1] / "src-tauri" / "icons"
image = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
draw = ImageDraw.Draw(image)
draw.rounded_rectangle((8, 8, 504, 504), radius=112, fill="#163d38")
try:
    font = ImageFont.truetype("arialbd.ttf", 188)
except OSError:
    font = ImageFont.truetype("DejaVuSans-Bold.ttf", 188)
draw.text((256, 256), "KEY", font=font, fill="#ffffff", anchor="mm", stroke_width=0)
image.save(root / "icon.png")
image.save(root / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
