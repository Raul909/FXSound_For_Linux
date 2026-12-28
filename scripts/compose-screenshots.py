#!/usr/bin/env python3
"""Build the README, store and social images from real app captures.

  1. Capture:  tests/audio-routing/screenshots.sh   (raw-{eq,effects,mic,mic-light,settings}.png)
  2. Compose:  scripts/compose-screenshots.py <dir with the raw captures>

Writes docs/screenshots/{equalizer,effects,microphone,microphone-light,settings,overview}.png,
docs/social-preview.png
(GitHub, 1280x640; also the website's og-image.png), docs/snap-store-banner.png
(1920x640) and the website screenshots. Needs ImageMagick (`magick`), rsvg-convert, oxipng (optional) and
the Inter font.
"""
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else ".")
# The app panel inside a 1040x1380 (2x) window capture, and its corner radius.
CROP, PW, PH, RADIUS = "958x1298+41+41", 958, 1298, 31

BG = (
    '<defs><linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">'
    '<stop offset="0" stop-color="#15151d"/><stop offset="1" stop-color="#0a0a0f"/>'
    '</linearGradient><filter id="sh" x="-20%" y="-20%" width="140%" height="140%">'
    '<feDropShadow dx="0" dy="18" stdDeviation="28" flood-color="#000" flood-opacity=".55"/>'
    "</filter></defs>"
)
SVG_OPEN = '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}">'


def run(*cmd):
    subprocess.run(cmd, check=True)


def icon_body():
    svg = open(os.path.join(ROOT, "src-tauri/icons/icon.svg")).read()
    svg = svg[svg.index("<svg"):]
    return svg[svg.index(">") + 1 : svg.rindex("</svg>")]


def panel(name, out):
    """Crop the app panel out of a window capture, with transparent corners."""
    run("magick", os.path.join(RAW, f"raw-{name}.png"), "-crop", CROP, "+repage", "-alpha", "set",
        "(", "-size", f"{PW}x{PH}", "xc:none", "-fill", "white",
        "-draw", f"roundrectangle 0,0 {PW - 1},{PH - 1} {RADIUS},{RADIUS}", ")",
        "-compose", "DstIn", "-composite", out)


def headline(w, h, left, icon_y, icon, title_y, title_px, sub_y, sub_px, sub_gap, panel_w, panel_right, panel_y, sub):
    ph = round(PH * panel_w / PW)
    return (
        SVG_OPEN.format(w=w, h=h) + BG + f'<rect width="{w}" height="{h}" fill="url(#bg)"/>'
        f'<svg x="{left - round(icon * 0.078)}" y="{icon_y}" width="{icon}" height="{icon}" viewBox="0 0 512 512">{icon_body()}</svg>'
        f'<text x="{left}" y="{title_y}" font-family="Inter" font-weight="700" font-size="{title_px}" fill="#ececf2" letter-spacing="-1">FXSound for Linux</text>'
        f'<text font-family="Inter" font-size="{sub_px}" fill="#9a9aa8">'
        f'<tspan x="{left}" y="{sub_y}">{sub[0]}</tspan>'
        f'<tspan x="{left}" y="{sub_y + sub_gap}">{sub[1]}</tspan></text>'
        f'<image x="{w - panel_w - panel_right}" y="{panel_y}" width="{panel_w}" height="{ph}" xlink:href="eq.png" filter="url(#sh)"/>'
        "</svg>"
    )


def overview():
    """Both themes side by side."""
    w, h, gap = 2236, 1488, 96
    x0, y0 = (w - 2 * PW - gap) // 2, (h - PH) // 2
    return (
        SVG_OPEN.format(w=w, h=h) + BG + f'<rect width="{w}" height="{h}" fill="url(#bg)"/>'
        f'<image x="{x0}" y="{y0}" width="{PW}" height="{PH}" xlink:href="eq.png" filter="url(#sh)"/>'
        f'<image x="{x0 + PW + gap}" y="{y0}" width="{PW}" height="{PH}" xlink:href="mic-light.png" filter="url(#sh)"/>'
        "</svg>"
    )


def main():
    shots = os.path.join(ROOT, "docs/screenshots")
    os.makedirs(shots, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        panel("eq", os.path.join(tmp, "eq.png"))
        panel("effects", os.path.join(tmp, "effects.png"))
        panel("settings", os.path.join(tmp, "settings.png"))
        panel("mic", os.path.join(tmp, "mic.png"))
        panel("mic-light", os.path.join(tmp, "mic-light.png"))
        layouts = {
            "overview": overview(),
            # GitHub covers every package, PulseAudio included.
            "social": headline(1280, 640, 80, 150, 100, 322, 60, 376, 23, 36, 450, 70, 96,
                               ("Equalizer and effects for everything your PC plays,",
                                "and noise suppression for your microphone.")),
            # The Snap Store banner: the snap itself needs PipeWire.
            "banner": headline(1920, 640, 200, 118, 116, 330, 76, 392, 30, 46, 600, 200, 64,
                               ("Equalizer, bass boost and effects for every app.",
                                "Noise suppression for your microphone. Free and open source.")),
        }
        for name, svg in layouts.items():
            with open(os.path.join(tmp, f"{name}.svg"), "w") as f:
                f.write(svg)
            run("rsvg-convert", os.path.join(tmp, f"{name}.svg"), "-o", os.path.join(tmp, f"{name}.png"))
        outputs = {
            "eq.png": [f"{shots}/equalizer.png", f"{ROOT}/landing/screenshot-eq.png"],
            "effects.png": [f"{shots}/effects.png", f"{ROOT}/landing/screenshot-effects.png"],
            "settings.png": [f"{shots}/settings.png", f"{ROOT}/landing/screenshot-settings.png"],
            "mic.png": [f"{shots}/microphone.png", f"{ROOT}/landing/screenshot-mic.png"],
            "mic-light.png": [f"{shots}/microphone-light.png"],
            "overview.png": [f"{shots}/overview.png"],
            "social.png": [f"{ROOT}/docs/social-preview.png", f"{ROOT}/landing/og-image.png"],
            "banner.png": [f"{ROOT}/docs/snap-store-banner.png"],
        }
        for src, dests in outputs.items():
            for dest in dests:
                shutil.copy(os.path.join(tmp, src), dest)
                if shutil.which("oxipng"):
                    run("oxipng", "-q", "-o", "4", "--strip", "safe", dest)
                print("wrote", os.path.relpath(dest, ROOT))


if __name__ == "__main__":
    main()
