# Measurements

`pocketale analyze` measured these values on 2026-12-12. The input is the
GOG macOS build (`game.ios`, 62,952,214 bytes, bytecode version 16) and its
212 Ogg Vorbis music files. This page holds only totals. It holds no asset
from the game.

## Size of each category

| Category             | Bytes           | Share  |
|----------------------|-----------------|--------|
| Music                | 93,809,893      | 59.8 % |
| Sound effects (AUDO) | 34,199,674      | 21.8 % |
| Textures (TXTR)      | 12,717,196      | 8.1 %  |
| Code                 | 5,596,276       | 3.6 %  |
| Rooms                | 4,507,012       | 2.9 %  |
| Text (STRG)          | 2,858,244       | 1.8 %  |
| Sprite and page data | 2,152,788       | 1.4 %  |
| Objects              | 748,612         | 0.5 %  |
| Fonts                | 149,296         | 0.1 %  |
| Other                | 23,116          | 0.0 %  |
| **Input**            | **156,762,107** |        |

The categories add up to the input size.

## Facts that change the plan

- **Music length: 8,561 s (142.7 min) in 212 files.** No two files have the
  same bytes.
- At the music budget of 4 MiB, all music fits only at 3.9 kbps. The lowest
  accepted bitrate is 12 kbps. Opus cannot go below 6 kbps.
- At 12 kbps mono, the music alone needs 12,841,950 bytes. That is more
  than the full limit of 10,485,760 bytes.
- At 6 kbps, the lowest bitrate of Opus, the music needs 6,420,975 bytes.
- Even with all 10 MiB for music, the bitrate is about 9.8 kbps.
- Sound effects (AUDO) are 32.6 MiB. Some entries are music-like cues. Six
  groups of entries have the same bytes.
- Page items: 570 groups with the same pixels, with 835 items that are
  copies.
- No asset is without a reference in the structure of the file.

## Repeats inside the music tracks

A scratch tool decoded each track to mono at 11,025 Hz with ffmpeg. It
compared the spectrum of frames 0.1 s apart and looked for the lag at which
the end of a track repeats an earlier section (a lag of 5 s or more, a
repeat of 3 s or more). On a synthetic track with a 15 s intro and a 20 s
section played three times, it found a 20.0 s loop and 40.1 s of repeats.
The correct value is 40 s.

| Threshold of similarity | Repeats  | Silence at start and end | Music to keep      |
|-------------------------|----------|--------------------------|--------------------|
| 0.92                    | 335.4 s  | 61.8 s                   | 8,164.0 s          |
| 0.85                    | 746.1 s  | 61.8 s                   | 7,753.3 s          |

Most tracks hold their loop one time only. Storing each loop once removes
at most about 9 % of the music.

With 7,753.3 s of music to keep:

- at 12 kbps, the music needs 11,629,950 bytes;
- at 6 kbps, it needs 5,814,975 bytes;
- the music budget of 4,194,304 bytes fits 4.3 kbps.

The tool did not look for tracks that are slowed or pitched copies of other
tracks.

## First shrink (2026-12-13)

`pocketale shrink` on the same copy, with no audio in `game.utp` yet.

| Section  | Packed bytes | Unpacked bytes | Budget          |
|----------|--------------|----------------|-----------------|
| Graphics | 5,756,204    | 48,252,238     | 3,145,728       |
| Text     | 724,747      | 2,858,260      | 1,048,576 for text, code and rooms together |
| Code     | 754,026      | 5,596,344      |                 |
| Rooms    | 427,896      | 4,507,028      |                 |
| Objects  | 104,216      | 748,628        |                 |
| Metadata | 173,987      | 2,154,852      |                 |
| **File** | **7,941,236** |               |                 |

Text, code, rooms and objects are still whole chunks, compressed with zstd.

The graphics hold 5,715 unique images from 6,550 page items in 288 atlases.
The atlases are 85.1 % full.

| Atlases | Pixels     | Bytes after zstd                  |
|---------|------------|-----------------------------------|
| 8-bit   | 38,306,743 | 3,285,629                         |
| 32-bit  | 2,250,584  | 2,517,946 (3,016,973 without the Paeth filter) |
| 4-bit   | 1,377,082  | 29,155                            |
| 2-bit   | 9,545      | 865                               |

189 images have more than 256 colours. They are 5 % of the pixels and 44 %
of the graphics bytes. A filter "same as the pixel above" on the 8-bit
indexes made them larger (3,958,489 bytes), so the shrinker does not use it.

## Build with sound (2026-12-13)

`pocketale verify out/build` on the same copy, with the macOS release
engine:

| Category        | Bytes     | Budget     |
|-----------------|-----------|------------|
| Engine          | 921,968   | 1,048,576  |
| Graphics        | 5,756,204 | 5,898,240  |
| Code, rooms, text and other chunks | 2,185,072 | 2,228,224 |
| Sound effects   | 559,990   | 655,360    |
| Music (notes)   | 176,553   | 262,144    |
| **Total**       | **9,599,787** | **10,485,760** |

- Sound effects: 231 AUDO entries (227 WAV, 4 Ogg Vorbis), 210 s in all.
  Opus at 24 kbps, mono, 24 kHz.
- Music: 212 tracks with 58,583 notes. The shrink step takes 54 s on 8
  cores.
- A run of each of the 336 rooms for 600 frames with key presses: no
  missing built-in function, no failed run. 12 rooms log errors of the
  game code when they start out of order, because the rooms before them
  did not set their variables.
