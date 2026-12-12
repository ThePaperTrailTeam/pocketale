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
