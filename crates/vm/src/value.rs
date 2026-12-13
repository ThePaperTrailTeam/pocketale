//! The values of GML: real numbers, strings, arrays, and undefined.

use std::{fmt, rc::Rc};

/// GameMaker 1.4 stores a two-dimensional array index as `i * 32000 + j`.
pub const ROW: i64 = 32000;

/// An array of one or two dimensions. Arrays are values: a write to a copy
/// does not change the original (copy on write through `Rc::make_mut`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Array {
    pub rows: Vec<Vec<Value>>,
}

impl Array {
    pub fn get(&self, index: i64) -> Option<&Value> {
        let (r, c) = (index.div_euclid(ROW), index.rem_euclid(ROW));
        self.rows.get(usize::try_from(r).ok()?)?.get(c as usize)
    }

    /// Writes an element. The array grows, and new elements are zero.
    pub fn set(&mut self, index: i64, v: Value) -> bool {
        if index < 0 {
            return false;
        }
        let (r, c) = ((index / ROW) as usize, (index % ROW) as usize);
        if self.rows.len() <= r {
            self.rows.resize(r + 1, Vec::new());
        }
        let row = &mut self.rows[r];
        if row.len() <= c {
            row.resize(c + 1, Value::Real(0.0));
        }
        row[c] = v;
        true
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    Real(f64),
    Str(Rc<str>),
    Array(Rc<Array>),
    #[default]
    Undefined,
}

impl Value {
    pub fn str(s: &str) -> Value {
        Value::Str(Rc::from(s))
    }

    pub fn bool(b: bool) -> Value {
        Value::Real(if b { 1.0 } else { 0.0 })
    }

    /// The real value. A string or an array gives `None`.
    pub fn as_real(&self) -> Option<f64> {
        match self {
            Value::Real(r) => Some(*r),
            Value::Undefined => Some(0.0),
            _ => None,
        }
    }

    /// The real value truncated to an integer, as GameMaker does for
    /// indexes and bit operations.
    pub fn as_int(&self) -> Option<i64> {
        self.as_real().map(|r| r as i64)
    }

    /// GameMaker counts a real above 0.5 as true.
    pub fn truthy(&self) -> bool {
        match self {
            Value::Real(r) => *r > 0.5,
            _ => false,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Real(r) => {
                // GameMaker writes a whole number with no decimals and other
                // numbers with two decimals.
                if r.fract() == 0.0 && r.abs() < 1e15 {
                    write!(f, "{}", *r as i64)
                } else {
                    write!(f, "{r:.2}")
                }
            }
            Value::Str(s) => f.write_str(s),
            Value::Array(_) => f.write_str("<array>"),
            Value::Undefined => f.write_str("undefined"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_dimensional_index_splits_into_row_and_column() {
        let mut a = Array::default();
        assert!(a.set(2 * ROW + 3, Value::Real(9.0)));
        assert_eq!(a.get(2 * ROW + 3), Some(&Value::Real(9.0)));
        assert_eq!(a.get(2 * ROW), Some(&Value::Real(0.0)));
        assert_eq!(a.get(ROW), None);
        assert!(!a.set(-1, Value::Real(1.0)));
    }

    #[test]
    fn truth_and_text() {
        assert!(Value::Real(0.6).truthy());
        assert!(!Value::Real(0.5).truthy());
        assert_eq!(Value::Real(3.0).to_string(), "3");
        assert_eq!(Value::Real(0.126).to_string(), "0.13");
    }
}
