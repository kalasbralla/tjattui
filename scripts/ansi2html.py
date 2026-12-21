# Turns a `tmux capture-pane -p -e` screen into HTML with one fixed cell per character.
# Usage: ansi2html.py <in.ansi> <out.html> <bg hex> <fg hex>. Prints the page size "w h".
import html
import re
import sys
import unicodedata

FONT = "JetBrainsMono Nerd Font Mono"
SIZE = 16
CELL_W = SIZE * 0.6  # JetBrains Mono advance is 600 of 1000 units
CELL_H = 20
PAD = 20

src, out, bg, fg = sys.argv[1:5]
BASE = ["000000", "cd0000", "00cd00", "cdcd00", "0000ee", "cd00cd", "00cdcd", "e5e5e5",
        "7f7f7f", "ff0000", "00ff00", "ffff00", "5c5cff", "ff00ff", "00ffff", "ffffff"]


def xterm(n):
    if n < 16:
        return BASE[n]
    if n < 232:
        n -= 16
        v = [0, 95, 135, 175, 215, 255]
        return "%02x%02x%02x" % (v[n // 36], v[n // 6 % 6], v[n % 6])
    g = 8 + (n - 232) * 10
    return "%02x%02x%02x" % (g, g, g)


def sgr(state, params):
    ps = [int(p) if p else 0 for p in params.split(";")] if params else [0]
    i = 0
    while i < len(ps):
        p = ps[i]
        if p == 0:
            state.clear()
        elif p in (1, 2, 3, 4, 7):
            state[p] = True
        elif p == 22:
            state.pop(1, None)
            state.pop(2, None)
        elif p in (23, 24, 27):
            state.pop(p - 20, None)
        elif 30 <= p <= 37 or 90 <= p <= 97:
            state["fg"] = BASE[p - 30 if p < 90 else p - 82]
        elif 40 <= p <= 47 or 100 <= p <= 107:
            state["bg"] = BASE[p - 40 if p < 100 else p - 92]
        elif p == 39:
            state.pop("fg", None)
        elif p == 49:
            state.pop("bg", None)
        elif p in (38, 48) and i + 1 < len(ps):
            key = "fg" if p == 38 else "bg"
            if ps[i + 1] == 5 and i + 2 < len(ps):
                state[key] = xterm(ps[i + 2])
                i += 2
            elif ps[i + 1] == 2 and i + 4 < len(ps):
                state[key] = "%02x%02x%02x" % tuple(ps[i + 2:i + 5])
                i += 4
        i += 1


def cell(ch, state):
    if ch.endswith("\ufe0f"):
        wide = True
    else:
        wide = unicodedata.east_asian_width(ch) in "WF"
    f = "#" + state.get("fg", fg)
    b = "#" + state.get("bg", bg)
    if state.get(7):
        f, b = b, f
    if state.get(2):
        f = "#" + "".join("%02x" % ((int(f[i:i + 2], 16) + int(b[i:i + 2], 16)) // 2) for i in (1, 3, 5))
    w = CELL_W * (2 if wide else 1)
    style = "width:%.2fpx;color:%s;background:%s" % (w, f, b)
    # Halfblocks are the images. Draw them as two exact halves, not as glyphs.
    if ch == "\u2580":
        return '<i style="width:%.2fpx;background:linear-gradient(%s 50%%,%s 50%%)"></i>' % (w, f, b)
    if ch == "\u2584":
        return '<i style="width:%.2fpx;background:linear-gradient(%s 50%%,%s 50%%)"></i>' % (w, b, f)
    if ch == "\u2588":
        return '<i style="width:%.2fpx;background:%s"></i>' % (w, f)
    if state.get(1):
        style += ";font-weight:bold"
    if state.get(3):
        style += ";font-style:italic"
    if state.get(4):
        style += ";text-decoration:underline"
    return '<i style="%s">%s</i>' % (style, html.escape(ch))


rows = []
cols = 0
for line in open(src, encoding="utf-8").read().split("\n"):
    state = {}
    cells = []
    width = 0
    last, last_state = "", {}
    for m in re.finditer(r"\x1b\[([0-9;]*)m|\x1b[^a-zA-Z]*[a-zA-Z]|(.)", line):
        ch = m.group(2)
        # U+FE0F asks for the emoji form of the char before it, which is then 2 cells wide.
        if ch == "\ufe0f" and cells:
            cells[-1] = cell(last + ch, last_state)
            width += 1
        elif ch is not None:
            cells.append(cell(ch, state))
            last, last_state = ch, dict(state)
            width += 2 if unicodedata.east_asian_width(ch) in "WF" else 1
        elif m.group(0).endswith("m"):
            sgr(state, m.group(1))
    rows.append("<div>%s</div>" % "".join(cells))
    cols = max(cols, width)
while rows and rows[-1] == "<div></div>":
    rows.pop()

w = int(cols * CELL_W + 2 * PAD + 1)
h = int(len(rows) * CELL_H + 2 * PAD)
page = """<!DOCTYPE html><meta charset="utf-8"><style>
body{margin:0;padding:%dpx;background:#%s;font:%dpx '%s',monospace}
div{height:%dpx;white-space:pre;display:flex}
i{display:inline-block;height:%dpx;line-height:%dpx;font-style:normal;text-align:center;overflow:visible}
</style>%s""" % (PAD, bg, SIZE, FONT, CELL_H, CELL_H, CELL_H, "\n".join(rows))
open(out, "w", encoding="utf-8").write(page)
print(w, h)
