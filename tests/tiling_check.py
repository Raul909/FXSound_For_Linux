"""Check one screenshot of the Tonelynx window for tests/tiling.sh.

Usage: convert shot.png -depth 8 rgb:- | tiling_check.py WIDTH HEIGHT LEAST

Passes when the panel covers at least LEAST percent of the page, and the
status bar (its green "Active" dot) has not been cut off.
"""
import sys

import numpy as np

width, height, least = (int(a) for a in sys.argv[1:4])
shot = np.frombuffer(sys.stdin.buffer.read(), np.uint8).reshape(height, width, 3).astype(int)

# The page is #030305, darker where the panel casts its shadow; the panel is
# brighter than both. GTK draws its own title bar above the page where the
# compositor doesn't: skip to the first row with the page's colour in the
# margin left of the panel.
margin = (shot[:, 8:12] - np.array([3, 3, 5]) <= 3).all(axis=(1, 2))
page = shot[int(np.argmax(margin)):]

ys, xs = np.nonzero((page - np.array([3, 3, 5]) > 3).any(axis=2))
if not len(ys):
    sys.exit("nothing was drawn")
w, h = xs.max() - xs.min() + 1, ys.max() - ys.min() + 1
cover = 100 * w * h // (page.shape[0] * page.shape[1])
status_bar = (np.abs(page - np.array([40, 202, 66])) < 12).all(axis=2).any()

print(f"the panel is {w}x{h}, {cover}% of the page")
if cover < least:
    sys.exit(f"it should cover at least {least}%")
if not status_bar:
    sys.exit("the status bar is cut off")
