#!/usr/bin/env python3
"""Draws the logo, the banner, and the favicon of pocketale.

Run it from any folder:

    python3 scripts/make-banner.py

It writes five files:

    assets/logo.svg      the mark on a dark tile
    assets/banner.svg    the parts of a game, the mark, the name, and a gauge
    assets/banner.png    the same banner as pixels, for places with no SVG
    assets/favicon.svg   the same picture as the logo
    assets/favicon.ico   the mark alone, at 16 and at 32 pixels

The mark is two books in a small pocket. The books are a big game. The
pocket is the small build that pocketale writes.

In the banner, the parts of a game fly into the pocket: a game pad, a
picture, a piece of music, and a page. Each part is smaller than the part
before it, and the last parts are only crumbs that fall in beside the
books. At the right are the name, the tagline, and a size gauge. The gauge is nearly full, but the build
stays under the 10 MiB line.

All the art is pixel art on a grid of cells. Each picture is a grid first.
The script then writes the grid as SVG paths and as PNG pixels. Thus the
SVG and the PNG show the same pixels. The name and the text use a pixel
font that this script holds. The files need no font on the machine of
the viewer.

The script uses only the standard library of Python. It writes the same
bytes each time.
"""

import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

NOTE = "<!-- scripts/make-banner.py writes this file. Change the script. -->"

# ---------------------------------------------------------------- the palette

PALETTE = {
    "O": "#0b0e14",  # the outline
    "T": "#2dd4bf",  # the pocket
    "t": "#0f9488",  # the shade of the pocket
    "h": "#5eead4",  # the light on the pocket
    "S": "#ccfbf1",  # the stitches
    "A": "#fbbf24",  # the cover of the tall book, and the rivets
    "a": "#d97706",  # the shade of the tall book
    "P": "#fef3c7",  # the pages and the label
    "V": "#a78bfa",  # the cover of the small book
    "v": "#7c3aed",  # the shade of the small book
}

PANEL = "#151821"
EDGE = "#2a303c"
DOT_DIM = "#1d212c"
DOT = "#262c39"
TEXT = "#9aa3b2"
GAUGE_EMPTY = "#222733"
GAUGE_LINE = "#3a4252"
LIMIT = "#f8fafc"

# The colors of the name, from left to right, one for each letter.
NAME_COLORS = (
    "#5eead4", "#5eead4", "#4fe3c6", "#45dbb9", "#6bdc9e",
    "#a3dc78", "#d4d65a", "#f2c94c", "#fbbf24",
)

# ---------------------------------------------------------------- the mark

# The mark is 16 by 16 cells. A dot is an empty cell.
MARK = (
    "..OOOOOOO.......",
    "..OaAAAPO.......",
    "..OaPPAPO.......",
    "..OaAAAPOOOOOO..",
    "..OaAAAPOvVVPO..",
    "..OaAAAPOvVVPO..",
    "..OaAAAPOvVVPO..",
    ".OOOOOOOOOOOOOO.",
    ".OAhhhhhhhhhAtO.",
    ".OSTSTSTSTSTStO.",
    ".OTTTTTTTTTTTtO.",
    ".OTSTTTTTTTTStO.",
    "..OTSTTTTTTStO..",
    "...OTSTTTTStO...",
    "....OTSSSStO....",
    ".....OOOOOO.....",
)


def mark_grid():
    return [[PALETTE[c] if c != "." else None for c in row] for row in MARK]


# ---------------------------------------------------------------- the font

# Each letter sits in rows 0 to 8. The baseline is under row 6. A capital
# uses rows 0 to 6. A small letter with a tail uses rows 7 and 8. The
# script cuts the empty columns from each side of a letter.
FONT = {
    "p": ("", "", "####.", "#...#", "#...#", "#...#", "####.", "#....", "#...."),
    "o": ("", "", ".###.", "#...#", "#...#", "#...#", ".###."),
    "c": ("", "", ".####", "#....", "#....", "#....", ".####"),
    "k": ("#....", "#....", "#..#.", "#.#..", "##...", "#.#..", "#..#."),
    "e": ("", "", ".###.", "#...#", "#####", "#....", ".####"),
    "t": (".#..", ".#..", "####", ".#..", ".#..", ".#..", "..##"),
    "a": ("", "", ".###.", "....#", ".####", "#...#", ".####"),
    "l": ("##.", ".#.", ".#.", ".#.", ".#.", ".#.", ".##"),
    "i": ("#", "", "#", "#", "#", "#", "#"),
    "A": (".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"),
    "B": ("####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."),
    "C": (".####", "#....", "#....", "#....", "#....", "#....", ".####"),
    "E": ("#####", "#....", "#....", "####.", "#....", "#....", "#####"),
    "G": (".####", "#....", "#....", "#.###", "#...#", "#...#", ".###."),
    "I": ("###", ".#.", ".#.", ".#.", ".#.", ".#.", "###"),
    "K": ("#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"),
    "L": ("#....", "#....", "#....", "#....", "#....", "#....", "#####"),
    "M": ("#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"),
    "N": ("#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#"),
    "O": (".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."),
    "P": ("####.", "#...#", "#...#", "####.", "#....", "#....", "#...."),
    "S": (".####", "#....", "#....", ".###.", "....#", "....#", "####."),
    "T": ("#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."),
    "0": (".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###."),
    "1": (".#.", "##.", ".#.", ".#.", ".#.", ".#.", "###"),
    "<": ("...#", "..#.", ".#..", "#...", ".#..", "..#.", "...#"),
    ".": ("", "", "", "", "", "", "#"),
}
SPACE = 3  # the width of a space, in pixels of the font


def glyph(char):
    """The lit cells of one letter as (column, row) pairs, and its width."""
    rows = FONT[char]
    cells = [(x, y) for y, row in enumerate(rows) for x, c in enumerate(row) if c == "#"]
    left = min(x for x, _ in cells)
    right = max(x for x, _ in cells)
    return [(x - left, y) for x, y in cells], right - left + 1


def text_width(text, scale):
    width = 0
    for char in text:
        width += (SPACE if char == " " else glyph(char)[1]) + 1
    return (width - 1) * scale


# ---------------------------------------------------------------- the grid

class Grid:
    """A picture of cells. Each cell holds a color, or None for no color."""

    def __init__(self, width, height):
        self.width = width
        self.height = height
        self.cells = [[None] * width for _ in range(height)]

    def set(self, x, y, color):
        if 0 <= x < self.width and 0 <= y < self.height:
            self.cells[y][x] = color

    def rect(self, x, y, w, h, color):
        for row in range(y, y + h):
            for col in range(x, x + w):
                self.set(col, row, color)

    def blit(self, picture, x, y, scale=1):
        for row, line in enumerate(picture):
            for col, color in enumerate(line):
                if color is not None:
                    self.rect(x + col * scale, y + row * scale, scale, scale, color)

    def text(self, text, x, y, scale, colors):
        """Writes text. Colors is one color, or one color for each letter."""
        for index, char in enumerate(text):
            if char == " ":
                x += (SPACE + 1) * scale
                continue
            cells, width = glyph(char)
            color = colors if isinstance(colors, str) else colors[index]
            for col, row in cells:
                self.rect(x + col * scale, y + row * scale, scale, scale, color)
            x += (width + 1) * scale


def rounded_panel(grid, radius, fill, edge):
    """Fills the grid with a panel that has stepped round corners."""
    w, h = grid.width, grid.height

    def inside(x, y):
        if not (0 <= x < w and 0 <= y < h):
            return False
        # The distance from the centre of the cell to the centre of the
        # nearest corner circle. It is 0 away from the corners.
        dx = max(radius - (x + 0.5), (x + 0.5) - (w - radius), 0)
        dy = max(radius - (y + 0.5), (y + 0.5) - (h - radius), 0)
        return dx * dx + dy * dy <= radius * radius

    for y in range(h):
        for x in range(w):
            if not inside(x, y):
                continue
            near = (inside(x - 1, y), inside(x + 1, y), inside(x, y - 1), inside(x, y + 1))
            grid.set(x, y, fill if all(near) else edge)


# ---------------------------------------------------------------- the logo

LOGO = 24  # the logo is 24 by 24 cells


def logo_grid():
    grid = Grid(LOGO, LOGO)
    rounded_panel(grid, 5, PANEL, EDGE)
    grid.blit(mark_grid(), 4, 4)
    return grid


# ---------------------------------------------------------------- the banner

WIDTH, HEIGHT = 280, 70  # cells
CELL = 4  # pixels for each cell of the banner
TAGLINE = ("A BIG GAME", "IN A SMALL POCKET.")
LABEL = "< 10 MiB"
NAME_X = 164
RULE_X = 155

# The parts of a game, as small icons. A dot is an empty cell.
ICON_COLORS = {
    "O": PALETTE["O"],
    "G": "#a78bfa",  # the body of the game pad
    "W": "#ede9fe",  # the cross on the game pad
    "B": "#fbbf24",  # the buttons on the game pad
    "K": "#7dd3fc",  # the sky in the picture
    "Y": "#fbbf24",  # the sun in the picture
    "H": "#2dd4bf",  # the hills in the picture
    "N": "#f472b6",  # the music
    "P": "#fef3c7",  # the page
    "L": "#a8a29e",  # the lines of text on the page
}

GAME_PAD = (
    "..OOOOOOOO..",
    ".OGGGGGGGGO.",
    "OGGWGGGGBGGO",
    "OGWWWGGBGBGO",
    "OGGWGGGGBGGO",
    "OGGGOOOOGGGO",
    ".OOO....OOO.",
)
PICTURE = (
    "OOOOOOOO",
    "OKKKKKKO",
    "OKKKKYKO",
    "OKKKKKKO",
    "OKKHKKKO",
    "OKHHHKHO",
    "OHHHHHHO",
    "OOOOOOOO",
)
MUSIC = (
    "..NNNNN",
    "..NNNNN",
    "..N...N",
    "..N...N",
    "NNN.NNN",
    "NNN.NNN",
)
PAGE = (
    "OOOOO.",
    "OPPPOO",
    "OLLPPO",
    "OPPPPO",
    "OLLLPO",
    "OPPPPO",
    "OLLPPO",
    "OOOOOO",
)

# The path of the parts into the pocket: the icon, its scale, and the
# centre of the icon. Each part is smaller than the part before it.
FLIGHT = (
    (GAME_PAD, 3, 24, 46),
    (PICTURE, 2, 54, 30),
    (MUSIC, 2, 74, 21),
    (PAGE, 1, 89, 15),
)
# After the icons, the parts are only squares: the side, and the centre.
CRUMBS = (
    (4, 98, 11),
    (3, 106, 8),
    (3, 113, 7),
    (2, 120, 7),
    (2, 126, 9),
    (2, 131, 12),
    (1, 135, 16),
    (1, 137, 20),
)
CRUMB_COLORS = (
    "#a78bfa", "#7dd3fc", "#f472b6", "#fef3c7",
    "#2dd4bf", "#fbbf24", "#ede9fe", "#7dd3fc",
)


def icon(picture):
    return [[ICON_COLORS[c] if c != "." else None for c in row] for row in picture]


def gauge(grid, x, y, width):
    """A size gauge. It is nearly full and it stops before the limit."""
    height = 7
    grid.rect(x, y, width, height, GAUGE_LINE)
    grid.rect(x + 1, y + 1, width - 2, height - 2, GAUGE_EMPTY)
    total = (width - 3) // 4
    for index in range(total - 1):  # one part of the gauge stays empty
        color = NAME_COLORS[index * len(NAME_COLORS) // total]
        grid.rect(x + 2 + index * 4, y + 2, 3, height - 4, color)
    # The limit: a white line at the end of the gauge.
    grid.rect(x + width - 1, y - 2, 1, height + 4, LIMIT)
    return x + width


def banner_grid():
    grid = Grid(WIDTH, HEIGHT)
    rounded_panel(grid, 6, PANEL, EDGE)

    # The dots in the back, at the right. They get stronger to the right.
    for y in range(5, HEIGHT - 3, 5):
        for x in range(RULE_X + 10, WIDTH - 3, 5):
            grid.set(x, y, DOT if x > 225 else DOT_DIM)

    # The parts of the game fly into the pocket and get smaller on the way.
    for picture, scale, cx, cy in FLIGHT:
        w, h = len(picture[0]) * scale, len(picture) * scale
        grid.blit(icon(picture), cx - w // 2, cy - h // 2, scale)
    for (side, cx, cy), color in zip(CRUMBS, CRUMB_COLORS):
        grid.rect(cx - side // 2, cy - side // 2, side, side, color)

    # The mark, at three times the size.
    grid.blit(mark_grid(), 100, 15, scale=3)

    grid.rect(RULE_X, 12, 1, HEIGHT - 24, EDGE)

    grid.text("pocketale", NAME_X, 8, 2, NAME_COLORS)
    grid.text(TAGLINE[0], NAME_X, 31, 1, TEXT)
    grid.text(TAGLINE[1], NAME_X, 41, 1, TEXT)
    label_width = text_width(LABEL, 1)
    name_width = text_width("pocketale", 2)
    end = gauge(grid, NAME_X, 54, name_width - label_width - 5)
    grid.text(LABEL, end + 5, 54, 1, LIMIT)
    return grid


# ---------------------------------------------------------------- the writers

def svg_paths(grid):
    """One path for each color. Each run of cells in a row is one rect."""
    runs = {}
    for y, row in enumerate(grid.cells):
        x = 0
        while x < grid.width:
            color = row[x]
            if color is None:
                x += 1
                continue
            start = x
            while x < grid.width and row[x] == color:
                x += 1
            runs.setdefault(color, []).append(f"M{start} {y}h{x - start}v1h-{x - start}z")
    return "\n  ".join(
        f'<path fill="{color}" d="{"".join(parts)}"/>' for color, parts in runs.items()
    )


def svg(grid, label, size, note=NOTE):
    width, height = size
    dims = f' width="{width}" height="{height}"' if width else ""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {grid.width} {grid.height}"{dims} shape-rendering="crispEdges" role="img" aria-label="{label}">
  <title>{label}</title>
  {note}
  {svg_paths(grid)}
</svg>
"""


def rgba(color):
    if color is None:
        return b"\x00\x00\x00\x00"
    return bytes.fromhex(color[1:]) + b"\xff"


def png(grid, scale):
    """A PNG file of the grid. Each cell is a square of scale by scale pixels."""
    rows = []
    for line in grid.cells:
        pixels = b"".join(rgba(color) * scale for color in line)
        rows.extend([b"\x00" + pixels] * scale)
    raw = b"".join(rows)

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", grid.width * scale, grid.height * scale, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def ico(images):
    """An ICO file that holds PNG images. Images is a list of (size, png)."""
    out = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    for size, data in images:
        out += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    return out + b"".join(data for _, data in images)


def mark_only():
    grid = Grid(16, 16)
    grid.blit(mark_grid(), 0, 0)
    return grid


def main():
    logo = logo_grid()
    banner = banner_grid()
    mark = mark_only()
    files = {
        "assets/logo.svg": svg(logo, "pocketale", (256, 256)),
        "assets/banner.svg": svg(
            banner,
            "pocketale. A big game in a small pocket.",
            (WIDTH * CELL, HEIGHT * CELL),
        ),
        "assets/banner.png": png(banner, CELL),
        "assets/favicon.svg": svg(
            logo,
            "pocketale",
            (None, None),
            note="<!-- scripts/make-banner.py writes this file from the logo. "
            "Change the script. -->",
        ),
        "assets/favicon.ico": ico([(16, png(mark, 1)), (32, png(mark, 2))]),
    }
    for name, content in files.items():
        path = ROOT / name
        path.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(content, str):
            path.write_text(content, encoding="utf-8")
        else:
            path.write_bytes(content)
        print(f"wrote {name}")


if __name__ == "__main__":
    main()
