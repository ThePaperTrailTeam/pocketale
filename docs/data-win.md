# The data.win format

This page records each layout that `pocketale-gmdata` reads. The source is
the documentation and the source code of UndertaleModTool. We read them for
the facts of the format. We do not copy their code.

All numbers are little endian. A pointer is a `u32` offset from the start
of the file. A pointer of zero means "no item".

## The FORM

| Offset | Size | Value                   |
|--------|------|-------------------------|
| 0      | 4    | `FORM`                  |
| 4      | 4    | length of the rest      |
| 8      | ...  | chunks, one after other |

A chunk is a 4-byte name, a `u32` length, and the data.

A **pointer list** is a `u32` count, then that many pointers.

A **string pointer** points at the text of a STRG entry, not at its
length. The `u32` length is the 4 bytes before the text.

## GEN8 (general information)

| Offset | Size | Value                    |
|--------|------|--------------------------|
| 0      | 1    | debugger disabled        |
| 1      | 1    | bytecode version         |
| 2      | 2    | padding                  |
| 4      | 4    | file name (string ptr)   |
| 8      | 4    | config (string ptr)      |
| 12     | 4    | last object ID           |
| 16     | 4    | last tile ID             |
| 20     | 4    | game ID                  |
| 24     | 16   | GUID                     |
| 40     | 4    | name (string ptr)        |

More fields follow. The tools do not read them yet.

## STRG (strings)

A pointer list. Each entry is a `u32` length, the UTF-8 text, and a zero
byte.

## TXTR (texture pages)

A pointer list. In GameMaker 1.4 each entry is a `u32` "scaled" value and a
pointer to a PNG file. The format does not store the PNG length. The reader
walks the PNG chunks up to and with `IEND`. Later GameMaker versions add
fields before the pointer. The tools do not support them.

## TPAG (texture page items)

A pointer list. Each entry is 22 bytes:

| Offset | Size | Value                     |
|--------|------|---------------------------|
| 0      | 2    | source x                  |
| 2      | 2    | source y                  |
| 4      | 2    | source width              |
| 6      | 2    | source height             |
| 8      | 2    | target x                  |
| 10     | 2    | target y                  |
| 12     | 2    | target width              |
| 14     | 2    | target height             |
| 16     | 2    | bounding width            |
| 18     | 2    | bounding height           |
| 20     | 2    | texture page index (i16)  |

Other chunks refer to a page item by its offset, not by its index.

## SPRT (sprites)

| Offset | Size | Value                          |
|--------|------|--------------------------------|
| 0      | 4    | name (string ptr)              |
| 4      | 4    | width                          |
| 8      | 4    | height                         |
| 12     | 16   | margins: left, right, bottom, top (i32) |
| 28     | 4    | transparent                    |
| 32     | 4    | smooth                         |
| 36     | 4    | preload                        |
| 40     | 4    | bounding box mode              |
| 44     | 4    | separate masks                 |
| 48     | 4    | origin x (i32)                 |
| 52     | 4    | origin y (i32)                 |
| 56     | ...  | frames: a pointer list of page items |

The collision masks follow the frames. A frame count of -1 marks a special
sprite of later GameMaker versions. The reader keeps its name and reads no
frames.

## BGND (backgrounds)

Name (string ptr), `u32` transparent, `u32` smooth, `u32` preload, then the
page item pointer at offset 16.

## FONT (fonts)

| Offset | Size | Value                     |
|--------|------|---------------------------|
| 0      | 4    | name (string ptr)         |
| 4      | 4    | display name (string ptr) |
| 8      | 4    | size                      |
| 12     | 4    | bold                      |
| 16     | 4    | italic                    |
| 20     | 2    | first character           |
| 22     | 1    | charset                   |
| 23     | 1    | antialiasing              |
| 24     | 4    | last character            |
| 28     | 4    | page item pointer         |

The glyph list follows.

## SOND (sounds)

| Offset | Size | Value                          |
|--------|------|--------------------------------|
| 0      | 4    | name (string ptr)              |
| 4      | 4    | flags                          |
| 8      | 4    | type (string ptr)              |
| 12     | 4    | file name (string ptr)         |
| 16     | 4    | effects                        |
| 20     | 4    | volume (f32)                   |
| 24     | 4    | pitch (f32)                    |
| 28     | 4    | audio group (i32), or preload  |
| 32     | 4    | AUDO index (i32)               |

Offset 28 is the audio group when the flag `0x64` is set and the bytecode
version is 14 or higher. Otherwise it is a preload value. An AUDO index of
-1 means a file outside data.win, for example a music track.

## AUDO (audio data)

A pointer list. Each entry is a `u32` length and the bytes of a WAV or Ogg
file.

## CODE (bytecode)

A pointer list. Each entry starts with a name (string ptr) and a `u32`
length of the bytecode.

- Bytecode version 14 or lower: the bytecode follows at once.
- Version 15 or higher: `u16` locals, `u16` arguments (the top bit is a
  flag), `i32` address of the bytecode relative to the position of this
  field, and a `u32` offset into the bytecode. Several entries can share
  the bytecode of one parent entry.

## ROOM (rooms)

A pointer list. Each entry starts with a name (string ptr). The analyzer
counts the size of a room as the span to the next entry, or to the end of
the chunk.

## Music

Undertale keeps its music as Ogg Vorbis files next to data.win. A SOND entry
with an AUDO index of -1 names the file. The analyzer reads the length of
each file from its Ogg pages: the first page gives the sample rate and the
channels, and the granule position of the last page gives the samples.
