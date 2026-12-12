//! Reads numbers, pointers and strings at fixed positions in a file.

use crate::Error;

/// Reads values at absolute positions. Each read checks the bounds, so a
/// damaged file gives an error and not a panic.
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    pub data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Reader { data }
    }

    fn take<const N: usize>(&self, at: usize, what: &'static str) -> Result<[u8; N], Error> {
        let end = at.checked_add(N).ok_or(Error::Truncated { at, what })?;
        let bytes = self
            .data
            .get(at..end)
            .ok_or(Error::Truncated { at, what })?;
        let mut out = [0u8; N];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    pub fn u8(&self, at: usize, what: &'static str) -> Result<u8, Error> {
        Ok(self.take::<1>(at, what)?[0])
    }

    pub fn u16(&self, at: usize, what: &'static str) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.take(at, what)?))
    }

    pub fn i16(&self, at: usize, what: &'static str) -> Result<i16, Error> {
        Ok(i16::from_le_bytes(self.take(at, what)?))
    }

    pub fn u32(&self, at: usize, what: &'static str) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.take(at, what)?))
    }

    pub fn i32(&self, at: usize, what: &'static str) -> Result<i32, Error> {
        Ok(i32::from_le_bytes(self.take(at, what)?))
    }

    pub fn f32(&self, at: usize, what: &'static str) -> Result<f32, Error> {
        Ok(f32::from_le_bytes(self.take(at, what)?))
    }

    /// Reads a pointer and checks that its target is in the file.
    /// A pointer of zero means "no item" and gives `None`.
    pub fn ptr(&self, at: usize, what: &'static str) -> Result<Option<usize>, Error> {
        let target = self.u32(at, what)? as usize;
        if target == 0 {
            return Ok(None);
        }
        if target >= self.data.len() {
            return Err(Error::BadPointer { at, target });
        }
        Ok(Some(target))
    }

    /// Reads a pointer list: a `u32` count, then that many pointers.
    /// A zero pointer in the list is kept out of the result.
    pub fn ptr_list(&self, at: usize, what: &'static str) -> Result<Vec<usize>, Error> {
        let count = self.u32(at, what)? as usize;
        // Each pointer takes 4 bytes. A count that cannot fit is damage.
        if count > (self.data.len().saturating_sub(at)) / 4 {
            return Err(Error::Truncated { at, what });
        }
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            if let Some(p) = self.ptr(at + 4 + i * 4, what)? {
                out.push(p);
            }
        }
        Ok(out)
    }

    /// Reads the string that a string pointer points to. The pointer points
    /// at the text. The `u32` length is the 4 bytes before the text.
    pub fn string_at(&self, ptr: usize) -> Result<&'a str, Error> {
        let len_at = ptr.checked_sub(4).ok_or(Error::BadPointer {
            at: ptr,
            target: ptr,
        })?;
        let len = self.u32(len_at, "string length")? as usize;
        let end = ptr.checked_add(len).ok_or(Error::Truncated {
            at: ptr,
            what: "string",
        })?;
        let bytes = self.data.get(ptr..end).ok_or(Error::Truncated {
            at: ptr,
            what: "string",
        })?;
        std::str::from_utf8(bytes).map_err(|_| Error::Utf8 { at: ptr })
    }

    /// Reads a string pointer at `at` and returns the string.
    /// A zero pointer gives an empty string.
    pub fn string_ptr(&self, at: usize, what: &'static str) -> Result<&'a str, Error> {
        match self.ptr(at, what)? {
            Some(p) => self.string_at(p),
            None => Ok(""),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_past_end_is_an_error() {
        let r = Reader::new(&[1, 2, 3]);
        assert_eq!(r.u16(0, "x").unwrap(), 0x0201);
        assert_eq!(
            r.u32(0, "x").unwrap_err(),
            Error::Truncated { at: 0, what: "x" }
        );
        assert!(r.u32(usize::MAX - 1, "x").is_err());
    }

    #[test]
    fn pointer_outside_file_is_an_error() {
        let data = 100u32.to_le_bytes();
        let r = Reader::new(&data);
        assert_eq!(
            r.ptr(0, "x").unwrap_err(),
            Error::BadPointer { at: 0, target: 100 }
        );
    }

    #[test]
    fn huge_pointer_list_count_is_an_error() {
        let data = u32::MAX.to_le_bytes();
        let r = Reader::new(&data);
        assert!(matches!(r.ptr_list(0, "x"), Err(Error::Truncated { .. })));
    }
}
