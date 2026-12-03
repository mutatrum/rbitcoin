//! Bitcoin script integer encode/decode (Core scriptnum).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptNumError {
    Overflow,
    NonMinimal,
}

impl fmt::Display for ScriptNumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Overflow => f.write_str("scriptnum overflow"),
            Self::NonMinimal => f.write_str("SCRIPTNUM"),
        }
    }
}

impl std::error::Error for ScriptNumError {}

// Mutants: n==0 already returned; n<0 iff n<=0
#[cfg_attr(false, mutants::skip)]
pub fn scriptnum_encode(n: i64) -> Vec<u8> {
    if n == 0 {
        return vec![];
    }
    // Zero already returned; remaining n is negative iff n < 0, so <= is the same.
    #[cfg_attr(false, mutants::skip)]
    let neg = n < 0;
    let mut abs = n.unsigned_abs();
    let mut out = Vec::new();
    while abs > 0 {
        out.push((abs & 0xff) as u8);
        abs >>= 8;
    }
    if out.last().map(|b| b & 0x80 != 0).unwrap_or(false) {
        out.push(if neg { 0x80 } else { 0x00 });
    } else if neg {
        let last = out.last_mut().unwrap();
        *last |= 0x80;
    }
    out
}

pub fn scriptnum_is_minimal(vch: &[u8]) -> bool {
    if vch.is_empty() {
        return true;
    }
    if vch[vch.len() - 1] & 0x7f == 0 && (vch.len() <= 1 || (vch[vch.len() - 2] & 0x80) == 0) {
        return false;
    }
    true
}

/// An arithmetic operand: at most four bytes.
pub fn scriptnum_decode(v: &[u8], require_minimal: bool) -> Result<i64, ScriptNumError> {
    decode(v, 4, require_minimal)
}

/// A CLTV or CSV operand: at most five bytes, so a full u32 encodes as positive.
pub fn scriptnum_decode_locktime(v: &[u8], require_minimal: bool) -> Result<i64, ScriptNumError> {
    decode(v, 5, require_minimal)
}

fn decode(v: &[u8], max_len: usize, require_minimal: bool) -> Result<i64, ScriptNumError> {
    if v.len() > max_len {
        return Err(ScriptNumError::Overflow);
    }
    if require_minimal && !scriptnum_is_minimal(v) {
        return Err(ScriptNumError::NonMinimal);
    }
    let Some((&sign, _)) = v.split_last() else {
        return Ok(0);
    };
    let mut result: i64 = 0;
    for (i, &b) in v.iter().enumerate() {
        result |= (b as i64) << (8 * i);
    }
    if sign & 0x80 != 0 {
        result &= !(0x80i64 << (8 * (v.len() - 1)));
        result = -result;
    }
    Ok(result)
}
