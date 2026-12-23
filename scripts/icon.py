"""Regenerate the multi-size Windows icon from the SVG using CairoSVG and Pillow."""
import io
import struct
from pathlib import Path
import cairosvg
from PIL import Image

root = Path(__file__).resolve().parents[1] / "src" / "res"
svg = (root / "memreduct.svg").read_bytes()
master = Image.open(io.BytesIO(cairosvg.svg2png(bytestring=svg, output_width=512, output_height=512)))
sizes = (16, 20, 24, 32, 40, 48, 64, 128, 256)
index = bytearray(struct.pack("<HHH", 0, 1, len(sizes)))
images = bytearray()
for n in sizes:
    im = master.resize((n,n), Image.Resampling.LANCZOS)
    if n >= 64:
        im = im.quantize(colors=256, dither=Image.Dither.NONE).convert("RGBA")
    stream = io.BytesIO()
    im.save(stream, format="PNG", optimize=True)
    data = stream.getvalue()
    offset = 6 + len(sizes)*16 + len(images)
    index.extend(struct.pack("<BBBBHHII", n%256, n%256, 0, 0, 1, 32, len(data), offset))
    images.extend(data)
(root / "memreduct.ico").write_bytes(index + images)
