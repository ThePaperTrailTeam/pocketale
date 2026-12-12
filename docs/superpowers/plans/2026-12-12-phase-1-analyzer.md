# Phase 1: the analyzer. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `pocketale analyze <game folder>` reads `data.win` and the music
folder and prints the size of each category, the largest assets,
duplicates, and assets that nothing refers to.

**Architecture:** `gmdata` reads the FORM file into a list of chunks and
reads the entries of the chunks that the report needs. `analyze` turns
that into a report. `cli` prints it. A test writer in `gmdata` builds
synthetic files, so no test reads game files.

**Tech Stack:** Rust 1.100.0, edition 2024. `clap` for the command line,
`sha2` for hashes, `png` to decode texture pages. Exact versions.

**Spec:** `docs/superpowers/specs/2026-12-12-pocketale-design.md`

## Global Constraints

- The repository never holds a game asset, string, script, or music.
- Tests build their input inside the test. No test reads a game file.
- Each dependency version is exact (`=x.y.z`).
- All text is ASD-STE100 Simplified Technical English. No em-dash. No emoji.
- One change per commit. Code and its tests in one commit. Docs apart.
- The "no reference" list is a hint. Nothing removes an asset because of it.

## Review Focus

- A truncated or damaged `data.win`: the reader returns an error that names
  the chunk and the offset. It does not panic. (Task 2 test.)
- A pointer that points outside the file: an error, not a panic. (Task 3.)
- A chunk that the reader does not know: the reader keeps it as "other"
  and counts its bytes. (Task 2 test.)
- A music folder with a file that is not Ogg Vorbis: the report lists it
  as "other audio" with its size, and continues. (Task 4 test.)
- A game folder with no `data.win`: a clear error that names the path.
  (Task 6 test.)

---

### Task 1: Workspace, CI, budget

**Files:** `Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`,
`clippy.toml`, `.gitignore`, `budget.toml`, `crates/*/Cargo.toml`,
`crates/*/src/lib.rs`, `crates/cli/src/main.rs`, `.github/workflows/ci.yml`.

- [ ] Workspace like hartwood: resolver 3, `crates/*`, workspace lints
      (`unsafe_code = "deny"`, clippy `all`, `unwrap_used = "warn"`),
      release profile `lto = true`, `codegen-units = 1`, `opt-level = "z"`,
      `panic = "abort"`, `strip = true`.
- [ ] `budget.toml` holds the table of the spec, in bytes.
- [ ] CI: format, then clippy and test on Linux, macOS, Windows.
- [ ] Run `cargo build`, `cargo clippy --all-targets -- -D warnings`.
- [ ] Commit: `build: add the cargo workspace` and `ci: check and test on
      three operating systems` (two commits).

### Task 2: The FORM reader

**Files:** `crates/gmdata/src/{lib.rs,error.rs,form.rs,writer.rs}`

**Produces:**
- `pub struct Form<'a> { pub data: &'a [u8], pub chunks: Vec<Chunk> }`
- `pub struct Chunk { pub name: [u8; 4], pub offset: usize, pub len: usize }`
  (`offset` is the first byte after the 8-byte header.)
- `pub fn Form::parse(data: &[u8]) -> Result<Form<'_>, Error>`
- `pub fn Form::chunk(&self, name: &[u8; 4]) -> Option<&Chunk>`
- `pub enum Error { Truncated { at: usize, what: &'static str }, BadMagic,
  BadPointer { at: usize, target: usize }, Utf8 { at: usize } }`
- `pub mod writer` (behind `cfg(any(test, feature = "test-writer"))`):
  `FormWriter` that builds chunks, pointer lists, strings, and fixes up
  absolute pointers.

- [ ] Test `parses_chunks_in_order`: a writer file with GEN8, STRG, AUDO
      gives three chunks with the right names, offsets and lengths.
- [ ] Test `truncated_file_is_an_error`: cut a valid file in the middle of
      a chunk. Expect `Error::Truncated`.
- [ ] Test `unknown_chunk_is_kept`: a chunk `ZZZZ` is in `chunks`.
- [ ] Implement. Commit: `feat: read the chunks of a data.win file`.

### Task 3: The entries of each chunk

**Files:** `crates/gmdata/src/{reader.rs,gen8.rs,strg.rs,txtr.rs,audo.rs,
sond.rs,tpag.rs,sprt.rs,code.rs,room.rs}`

**Produces:**
- `Reader` with `u8 u16 u32 i32 f32`, `ptr_list(offset) -> Vec<usize>`,
  `string_at(ptr) -> &str` (a string pointer points at the text; the
  `u32` length is the 4 bytes before it).
- `Gen8 { bytecode_version: u8, name: String, game_id: u32 }`
- `Strings(Vec<StrEntry { offset, len }>)`
- `Texture { offset, png_len }` (the PNG length comes from its chunks,
  up to and with IEND)
- `AudioData { offset, len }`
- `Sound { name, flags, file_name, audio_id: i32, group_id: i32 }`
- `PageItem { src_x, src_y, src_w, src_h, ..., texture: u16 }`, keyed by
  its offset, because sprites point at it by offset.
- `Sprite { name, width, height, page_items: Vec<usize> }`
- `CodeEntry { name, len }`
- `Room { name, offset, len }` (the span up to the next entry)
- `pub fn Game::read(form: &Form) -> Result<Game, Error>` collects all of
  them. A chunk that is missing gives an empty list.

Layouts follow the GameMaker 1.4 format that UndertaleModTool documents.
Read the documentation. Do not copy its code. Write each layout and each
version branch into `docs/data-win.md` in a separate commit.

- [ ] One test per chunk, built with `FormWriter`, that reads back the
      values it wrote.
- [ ] Test `pointer_outside_file_is_an_error`.
- [ ] Commit per chunk group: strings and GEN8; textures and page items;
      sounds and audio; sprites; code; rooms.

### Task 4: The music folder

**Files:** `crates/gmdata/src/ogg.rs`

**Produces:** `pub struct OggInfo { pub sample_rate: u32, pub channels: u8,
pub samples: u64 }`, `pub fn ogg_info(data: &[u8]) -> Option<OggInfo>`.
Sample rate and channels come from the Vorbis identification header in the
first page. `samples` is the granule position of the last page.

- [ ] Test `reads_rate_channels_and_length` on a synthetic three-page Ogg
      stream that the test builds (the CRC is not checked).
- [ ] Test `not_ogg_gives_none`.
- [ ] Commit: `feat: read the length of an Ogg Vorbis file`.

### Task 5: The report

**Files:** `crates/analyze/src/{lib.rs,category.rs,dupes.rs,refs.rs,
report.rs}`

**Produces:** `pub fn analyze(data_win: &[u8], music: &[(String, Vec<u8>)])
-> Result<Report, gmdata::Error>` and `impl Display for Report`.

- Categories: textures (TXTR), sound effects (AUDO), code (CODE, VARI,
  FUNC, SCPT), rooms (ROOM), text (STRG), fonts (FONT), objects (OBJT),
  sprite and page data (SPRT, BGND, TPAG), music (folder), other (the
  rest, with the 8-byte chunk headers). The sum equals the input size.
- Largest: the 30 largest of textures, embedded audio, music files, code
  entries, rooms.
- Duplicates: by SHA-256 of the raw bytes for audio and music; by SHA-256
  of the decoded RGBA pixels of each page item region.
- No reference: AUDO entries that no sound uses; page items that no
  sprite, background or font uses; texture pages that no page item uses.
- Music total length in seconds, and the Opus bitrate that fits the music
  budget (`budget * 8 / seconds`), with a warning below 12 kbps.

- [ ] Test `categories_sum_to_input_size`.
- [ ] Test `finds_duplicate_audio` and `finds_duplicate_page_items`.
- [ ] Test `finds_audio_no_sound_uses`.
- [ ] Commit per part.

### Task 6: The command

**Files:** `crates/cli/src/main.rs`

- [ ] `pocketale analyze <folder>` finds `data.win` and every `*.ogg` in
      the folder (not in subfolders) and prints the report.
- [ ] Test (integration, `assert` on output) `missing_data_win_names_path`.
- [ ] Commit: `feat: add the analyze command`.
