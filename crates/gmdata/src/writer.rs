//! Builds synthetic data.win files for tests.
//!
//! The writer keeps the whole file in memory, so a pointer is the position
//! in its buffer. A test reserves a slot for a pointer and patches the slot
//! when it knows the target.

/// Builds a FORM file.
#[derive(Debug, Default)]
pub struct FormWriter {
    buf: Vec<u8>,
    chunk_start: Option<usize>,
}

impl FormWriter {
    /// Starts a file with the FORM header. `finish` sets the length.
    pub fn new() -> Self {
        let mut w = FormWriter {
            buf: Vec::new(),
            chunk_start: None,
        };
        w.buf.extend_from_slice(b"FORM");
        w.u32(0);
        w
    }

    /// The position of the next byte. This is the value of a pointer to it.
    pub fn pos(&self) -> u32 {
        self.buf.len() as u32
    }

    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn i16(&mut self, v: i16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn bytes(&mut self, v: &[u8]) {
        self.buf.extend_from_slice(v);
    }

    /// Writes a placeholder `u32` and returns its position.
    pub fn slot(&mut self) -> u32 {
        let at = self.pos();
        self.u32(0);
        at
    }

    /// Writes `value` into the slot at `at`.
    pub fn patch(&mut self, at: u32, value: u32) {
        let at = at as usize;
        self.buf[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// Writes a pointer list with `count` slots and returns the slots.
    pub fn ptr_list(&mut self, count: usize) -> Vec<u32> {
        self.u32(count as u32);
        (0..count).map(|_| self.slot()).collect()
    }

    /// Writes a string in the STRG form: a `u32` length, the text, and a
    /// zero byte. Returns the pointer to the text, which is the value that
    /// other chunks store.
    pub fn string(&mut self, s: &str) -> u32 {
        self.u32(s.len() as u32);
        let at = self.pos();
        self.bytes(s.as_bytes());
        self.u8(0);
        at
    }

    pub fn begin_chunk(&mut self, name: &[u8; 4]) {
        assert!(self.chunk_start.is_none(), "a chunk is already open");
        self.bytes(name);
        self.u32(0);
        self.chunk_start = Some(self.buf.len());
    }

    pub fn end_chunk(&mut self) {
        let start = self.chunk_start.take().expect("no chunk is open");
        let len = (self.buf.len() - start) as u32;
        self.patch(start as u32 - 4, len);
    }

    /// Sets the FORM length and returns the file.
    pub fn finish(mut self) -> Vec<u8> {
        assert!(self.chunk_start.is_none(), "a chunk is still open");
        let len = (self.buf.len() - 8) as u32;
        self.patch(4, len);
        self.buf
    }
}
