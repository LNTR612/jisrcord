# Makes every icon from jisrcord.png, which is jisrcord.svg at 1024 px (make.py draws that): python icons.py
from pathlib import Path
from PIL import Image
here = Path(__file__).parent; assets, site = here.parent, here.parents[2] / 'site/public'
logo = Image.open(here / 'jisrcord.png').convert('RGBA'); logo = logo.crop(logo.getbbox())
def on(size, high):
    w = round(logo.width * high / logo.height); out = Image.new('RGBA', (size, size)); out.paste(logo.resize((w, high), Image.LANCZOS), ((size - w) // 2, (size - high) // 2)); return out
big = on(256, 252)
for f in (assets / 'icon.png', assets / 'installer.png', site / 'img/icon.png'): big.save(f, optimize=True)
sizes = [16, 24, 32, 48, 64, 96, 128, 256]; all = [on(n, n if n < 64 else n - 2) for n in sizes]
for f in (assets / 'jisr.ico', assets / 'installer.ico', site / 'favicon.ico'): all[-1].save(f, sizes=[(n, n) for n in sizes], append_images=all[:-1])
on(72, 52).save(assets / 'makers.png', optimize=True)  # as small as Nitro's badge
