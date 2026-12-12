"""Generate a muted monochrome installer mark and wizard surfaces."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

root = Path(__file__).resolve().parent
background = (224, 226, 221)
ink = (72, 80, 77)
mark = Image.new("RGBA", (256, 256), (0, 0, 0, 0))
draw = ImageDraw.Draw(mark)
draw.rounded_rectangle((12, 12, 244, 244), radius=42, fill=background + (255,), outline=(174, 184, 177, 255), width=4)
font = ImageFont.truetype("C:/Windows/Fonts/segoeuib.ttf", 154)
box = draw.textbbox((0, 0), "R", font=font)
draw.text(((256 - box[2]) / 2, (256 - (box[3] - box[1])) / 2 - box[1]), "R", font=font, fill=ink + (255,))
mark.save(root / "reducto.ico", sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
for name, size, icon_size in [("wizard.bmp", (164, 314), 94), ("wizard-small.bmp", (55, 58), 42)]:
    image = Image.new("RGB", size, background)
    icon = mark.resize((icon_size, icon_size), Image.Resampling.LANCZOS)
    image.paste(icon, ((size[0] - icon_size) // 2, (size[1] - icon_size) // 2), icon)
    image.save(root / name)
