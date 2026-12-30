"""Writes icon.svg, the icon of the application, into the current directory: a block with a bore, on the red of the team"""
from math import cos, radians, sin

SIZE, GAP = 300, 0.80
corner = [(512 + SIZE * cos(radians(a)), 512 + SIZE * sin(radians(a))) for a in (-90, -30, 30, 90, 150, 210)]
middle = (512, 512)
faces = [([corner[5], corner[0], corner[1], middle], 1), ([corner[5], middle, corner[3], corner[4]], 0.72), ([middle, corner[1], corner[2], corner[3]], 0.46)]


def face(points, light):
    x, y = (sum(p[i] for p in points) / 4 for i in (0, 1))
    inner = " ".join(f"{x + (a - x) * GAP:.1f},{y + (b - y) * GAP:.1f}" for a, b in points)
    return f'<polygon opacity="{light}" points="{inner}" fill="#fff" stroke="#fff" stroke-width="34" stroke-linejoin="round"/>'


with open("icon.svg", "w") as f:
    f.write(f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#d4213d"/><stop offset="1" stop-color="#8a0f26"/></linearGradient></defs>
<rect x="100" y="100" width="824" height="824" rx="186" fill="url(#g)"/>
{"".join(face(*x) for x in faces)}
<ellipse cx="512" cy="{512 - SIZE / 2}" rx="88" ry="51" fill="#c01b36"/>
</svg>
""")
