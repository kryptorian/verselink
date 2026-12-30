#!/usr/bin/env python3
"""Builds web/themes.css from tools/themes/.

colours.json   every blue the original look uses, as r,g,b. web/dashboard.css reads each one from a
               variable (--k<hex>); the defaults below ARE the original Star Citizen style look.
overlay/       the same themes for the overlays (web/overlay/themes.css).
<theme>.css    the theme's own colours and shapes. Its accent and tint recolour all of those blues.
Run after changing a theme:  python3 tools/make_themes.py
"""
import colorsys, json, pathlib, re

ROOT = pathlib.Path(__file__).parent
# accent: bright blues become this. tint: hue/saturation of dark fills. text: hue/saturation of pale blues.
THEMES = {
    "glass": dict(accent=(127, 233, 255), tint=(40, 38, 96), text=(200, 212, 255)),
    "amber": dict(accent=(255, 179, 71), tint=(60, 38, 16), text=(255, 217, 160)),
    "carbon": dict(accent=(156, 199, 255), tint=(40, 44, 52), text=(226, 232, 240)),
    "nebula": dict(accent=(63, 242, 216), tint=(52, 28, 110), text=(226, 214, 255)),
}
hls = lambda c: colorsys.rgb_to_hls(*(v / 255 for v in c))
rgb = lambda h, l, s: ", ".join(str(round(v * 255)) for v in colorsys.hls_to_rgb(h, min(max(l, 0), 1), min(max(s, 0), 1)))
BASE_L = hls((63, 224, 255))[1]

def recolour(c, t):
    h, l, s = hls(c)
    if l < .3:
        th, _, ts = hls(t["tint"]); return rgb(th, l, ts * min(1, s * 1.4))
    if l > .8 or s < .4:
        th, _, ts = hls(t["text"]); return rgb(th, l, ts * s)
    th, tl, ts = hls(t["accent"]); return rgb(th, tl + (l - BASE_L) * .8, ts * (.5 + s / 2))

def scope(name, css):
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
    top, out = f'html[data-theme="{name}"]', []
    for sel, body in re.findall(r"([^{}]+)\{([^{}]*)\}", css):
        parts = []
        for s in (x.strip() for x in sel.split(",")):
            # A player's own Dashboard background picture wins over the theme's.
            parts.append(top if s == ":root" else f"{top} body:not(.has-bg)" if s == "body" else f"{top} {s}")
        out.append(f"{', '.join(parts)} {{{body.rstrip()} }}")
    return "\n".join(out)

colours = json.loads((ROOT / "themes/colours.json").read_text())
block = lambda sel, f: sel + " {\n" + "\n".join(f"  --k{k}: {f(v)};" for k, v in sorted(colours.items())) + "\n}\n"
css = "/* Made by tools/make_themes.py: edit tools/themes/, not this file. */\n/* The original look. */\n" + block(":root", lambda v: ", ".join(map(str, v)))
for name, t in THEMES.items():
    css += f"\n/* ---- {name} */\n" + block(f'html[data-theme="{name}"]', lambda v: recolour(v, t))
    css += scope(name, (ROOT / f"themes/{name}.css").read_text()) + "\n"
    css += f'html[data-theme="{name}"] {{ --hull-ok: rgb({", ".join(map(str, t["accent"]))}); }}\n'
css += """
/* Let the page background fill the window on short pages, and stay put while scrolling. */
html[data-theme]:not(:has(body.has-bg)) { background: none; }
html[data-theme] body:not(.has-bg) { background-attachment: fixed !important; }
/* Warnings and button results keep their own colours in every theme. */
html[data-theme] .card.panel.alerting { border-color: rgba(255, 180, 59, .8) !important; box-shadow: 0 0 16px rgba(255, 180, 59, .3) !important; }
html[data-theme] .ctl.ctl.res-ok { border-color: var(--green) !important; }
html[data-theme] .ctl.ctl.res-bad { border-color: var(--red) !important; }
"""
(ROOT.parent / "web/themes.css").write_text(css)
# web/tint.js recolours the same blues in the page, for a colour the player picks.
tint = ROOT.parent / "web/tint.js"
tint.write_text(re.sub(r'const BLUES = "[^"]*";', f'const BLUES = "{",".join(sorted(colours))}";', tint.read_text()))

# The overlays (OBS and over the game) have their own small look: the same blues, then
# tools/themes/overlay/<theme>.css. Without a theme they are exactly web/overlay/overlay.css.
css = "/* Made by tools/make_themes.py: edit tools/themes/overlay/, not this file. */\n"
for name, t in THEMES.items():
    css += f"\n/* ---- {name} */\n" + block(f'html[data-theme="{name}"]', lambda v: recolour(v, t))
    css += scope(name, (ROOT / f"themes/overlay/{name}.css").read_text()) + "\n"
css += """
/* Alerts keep the warning colour in every theme. */
html[data-theme] .bubble.bubble.alert { border-color: var(--warn); background: rgba(10, 8, 14, .92); }
html[data-theme] .bubble.bubble.alert .who { color: var(--warn); }
html[data-theme] .drone.drone.alert .shell { stroke: var(--warn); }
"""
(ROOT.parent / "web/overlay/themes.css").write_text(css)
