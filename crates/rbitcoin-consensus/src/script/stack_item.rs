//! One element of the script stack.

use std::cell::OnceCell;
use std::ops::Deref;
use std::rc::Rc;

use bitcoin::hashes::{ripemd160, Hash};
use rbitcoin_primitives::{scriptnum_encode_array, SCRIPTNUM_ENCODE_MAX};

use super::crypto;
use super::interpreter::MAX_SCRIPT_ELEMENT_SIZE;

/// Holds every opcode result but a 32-byte digest.
const INLINE_MAX: usize = 22;
const _: () = assert!(SCRIPTNUM_ENCODE_MAX <= INLINE_MAX);
/// `OP_ROLL` shifts up to 999 of these, so an item stays as small as a `Vec`.
const _: () = assert!(size_of::<StackItem<'_>>() == size_of::<Vec<u8>>());

/// An immutable script stack element.
///
/// No opcode edits an element or builds one longer than 32 bytes. A longer
/// element is therefore always a witness item or a script push, and borrows
/// the transaction for `'a`. A clone copies at most 24 bytes, never a
/// long item's bytes.
///
/// Nothing meters hashing or truth tests against the validation weight, so
/// the clones of an item above [`MAX_SCRIPT_ELEMENT_SIZE`] share one
/// `LargeItem`, and a script hashes or tests its bytes once per kind of read.
#[derive(Clone, Debug)]
pub struct StackItem<'a>(Repr<'a>);

#[derive(Clone, Debug)]
enum Repr<'a> {
    Borrowed(&'a [u8]),
    Inline { len: u8, bytes: [u8; INLINE_MAX] },
    Digest32(Rc<[u8; 32]>),
    Large(Rc<LargeItem<'a>>),
}

#[derive(Debug)]
struct LargeItem<'a> {
    bytes: &'a [u8],
    is_true: bool,
    ripemd160: OnceCell<[u8; 20]>,
    sha1: OnceCell<[u8; 20]>,
    sha256: OnceCell<[u8; 32]>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum HashOp {
    Ripemd160,
    Sha1,
    Sha256,
    Hash160,
    Hash256,
}

#[cfg(debug_assertions)]
thread_local! {
    /// Bytes this thread hashed for an opcode or scanned for truth, and bytes
    /// of large items it compared.
    static ITEM_BYTES_READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn item_bytes_read() -> u64 {
    ITEM_BYTES_READ.get()
}

#[inline]
fn note_read(_bytes: &[u8]) {
    #[cfg(debug_assertions)]
    ITEM_BYTES_READ.set(ITEM_BYTES_READ.get() + _bytes.len() as u64);
}

/// The three hashes that read an item. Every hash opcode is built from them.
trait BaseHashes {
    fn ripemd160(&self) -> [u8; 20];
    fn sha1(&self) -> [u8; 20];
    fn sha256(&self) -> [u8; 32];

    fn digest(&self, op: HashOp) -> StackItem<'static> {
        match op {
            HashOp::Ripemd160 => StackItem::digest20(self.ripemd160()),
            HashOp::Sha1 => StackItem::digest20(self.sha1()),
            HashOp::Sha256 => StackItem::digest32(self.sha256()),
            HashOp::Hash160 => StackItem::digest20(self.sha256().ripemd160()),
            HashOp::Hash256 => StackItem::digest32(self.sha256().sha256()),
        }
    }
}

impl BaseHashes for [u8] {
    fn ripemd160(&self) -> [u8; 20] {
        note_read(self);
        ripemd160::Hash::hash(self).to_byte_array()
    }

    fn sha1(&self) -> [u8; 20] {
        note_read(self);
        crypto::sha1(self)
    }

    fn sha256(&self) -> [u8; 32] {
        note_read(self);
        crypto::sha256(self)
    }
}

/// Each hash of the item is computed when a script first needs it, then kept.
impl BaseHashes for LargeItem<'_> {
    fn ripemd160(&self) -> [u8; 20] {
        *self.ripemd160.get_or_init(|| self.bytes.ripemd160())
    }

    fn sha1(&self) -> [u8; 20] {
        *self.sha1.get_or_init(|| self.bytes.sha1())
    }

    fn sha256(&self) -> [u8; 32] {
        *self.sha256.get_or_init(|| self.bytes.sha256())
    }
}

fn is_true(bytes: &[u8]) -> bool {
    note_read(bytes);
    bitcoin::script::read_scriptbool(bytes)
}

impl<'a> StackItem<'a> {
    pub(crate) const EMPTY: Self = Self(Repr::Borrowed(&[]));
    pub(crate) const ONE: Self = Self(Repr::Borrowed(&[1]));

    /// A witness item or a script push.
    #[inline]
    #[doc(hidden)]
    pub fn borrowed(bytes: &'a [u8]) -> Self {
        if bytes.len() <= MAX_SCRIPT_ELEMENT_SIZE {
            return Self(Repr::Borrowed(bytes));
        }
        Self(Repr::Large(Rc::new(LargeItem {
            bytes,
            is_true: is_true(bytes),
            ripemd160: OnceCell::new(),
            sha1: OnceCell::new(),
            sha256: OnceCell::new(),
        })))
    }

    #[inline]
    pub(crate) fn boolean(value: bool) -> Self {
        if value {
            Self::ONE
        } else {
            Self::EMPTY
        }
    }

    #[inline]
    pub(crate) fn number(value: i64) -> Self {
        let (encoded, len) = scriptnum_encode_array(value);
        Self::inline(encoded, len)
    }

    pub(crate) fn hash(&self, op: HashOp) -> Self {
        match &self.0 {
            Repr::Large(item) => item.digest(op),
            _ => self.deref().digest(op),
        }
    }

    /// Core `CastToBool`.
    pub(crate) fn is_true(&self) -> bool {
        match &self.0 {
            Repr::Large(item) => item.is_true,
            _ => is_true(self),
        }
    }

    fn digest20(digest: [u8; 20]) -> Self {
        Self::inline(digest, 20)
    }

    fn digest32(digest: [u8; 32]) -> Self {
        Self(Repr::Digest32(Rc::new(digest)))
    }

    /// The first `len` bytes of `src`. The copy is `N` bytes, a constant.
    #[inline]
    fn inline<const N: usize>(src: [u8; N], len: usize) -> Self {
        let mut bytes = [0; INLINE_MAX];
        bytes[..N].copy_from_slice(&src);
        Self(Repr::Inline {
            len: len as u8,
            bytes,
        })
    }
}

impl PartialEq for StackItem<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Repr::Large(a), Repr::Large(b)) => Rc::ptr_eq(a, b) || bytes_eq(a.bytes, b.bytes),
            // Of different lengths if one of them is large.
            _ => **self == **other,
        }
    }
}

/// `a == b`, many bytes at a time. A script can repeat this on two large
/// items, 12 GB in a block, and slice equality calls `memcmp`, which in the
/// musl release binaries goes byte by byte.
fn bytes_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    note_read(a);
    let (a_chunks, a_tail) = a.as_chunks::<64>();
    let (b_chunks, b_tail) = b.as_chunks::<64>();
    let chunk_eq = |(x, y): (&[u8; 64], &[u8; 64])| {
        x.iter().zip(y).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
    };
    a_chunks.iter().zip(b_chunks).all(chunk_eq) && a_tail == b_tail
}

impl Deref for StackItem<'_> {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        match &self.0 {
            Repr::Borrowed(bytes) => bytes,
            Repr::Inline { len, bytes } => &bytes[..usize::from(*len)],
            Repr::Digest32(digest) => digest.as_slice(),
            Repr::Large(item) => item.bytes,
        }
    }
}
