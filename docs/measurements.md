# Measurements

`pocketale analyze` measured these values on 2026-12-12. The input is the
GOG macOS build (`game.ios`, 62,952,214 bytes, bytecode version 16) and its
212 Ogg Vorbis music files. This page holds only totals. It holds no asset
from the game.

## Size of each category

| Category             | Bytes       | Share  |
|----------------------|-------------|--------|
| Music                | 93,804,000  | 59.8 % |
| Sound effects (AUDO) | 34,204,000  | 21.8 % |
| Textures (TXTR)      | 12,719,000  | 8.1 %  |
| Code                 | 5,599,000   | 3.6 %  |
| Rooms                | 4,509,000   | 2.9 %  |
| Text (STRG)          | 2,863,000   | 1.8 %  |
| Sprite and page data | 2,150,000   | 1.4 %  |
| Objects              | 749,000     | 0.5 %  |
| Fonts                | 149,000     | 0.1 %  |
| Other                | 23,000      | 0.0 %  |
| **Input**            | **156,762,107** |    |

The byte values are rounded to the nearest thousand from the MiB values of
the report. The input total is exact.

## Facts that change the plan

- **Music length: 8,561 s (142.7 min) in 212 files.** No two files have the
  same bytes.
- At the music budget of 4 MiB, all music fits only at 3.9 kbps. The lowest
  accepted bitrate is 12 kbps. Opus cannot go below 6 kbps.
- At 12 kbps mono, the music alone needs about 12.8 MB. That is more than
  the full limit of 10,485,760 bytes.
- Even with all 10 MiB for music, the bitrate is about 9.8 kbps.
- Sound effects (AUDO) are 32.6 MiB. Some entries are music-like cues. Six
  groups of entries have the same bytes.
- Page items: 570 groups with the same pixels, with 835 items that are
  copies.
- No asset is without a reference in the structure of the file.
