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

/// Longest encoding of an `i64`: eight magnitude bytes and a sign byte.
pub const SCRIPTNUM_ENCODE_MAX: usize = 9;

pub fn scriptnum_encode(n: i64) -> Vec<u8> {
    let (bytes, len) = scriptnum_encode_array(n);
    bytes[..len].to_vec()
}

/// [`scriptnum_encode`] without the allocation: the encoding is the first
/// `len` bytes of the array.
#[inline]
pub fn scriptnum_encode_array(n: i64) -> ([u8; SCRIPTNUM_ENCODE_MAX], usize) {
    let abs = n.unsigned_abs();
    // The sign takes the top bit of the last byte, so `abs` needs one bit more.
    let bits = u64::BITS - abs.leading_zeros();
    let len = if abs == 0 { 0 } else { bits as usize / 8 + 1 };
    let mut out = [0; SCRIPTNUM_ENCODE_MAX];
    out[..8].copy_from_slice(&abs.to_le_bytes());
    if n < 0 {
        out[len - 1] |= 0x80;
    }
    (out, len)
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
