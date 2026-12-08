//! Per-session variable difficulty (Vardiff) and `SetTarget` `targetId` tracking
//! (Spec §5).
//!
//! Re-exported from [`stratum_local`].

pub use stratum_local::{
    cmp_u256_le, max_target_le, min_target_le, target_from_difficulty, Vardiff, VardiffConfig,
};

/// Return `true` if `hash_le <= target_le` as 256-bit little-endian integers.
pub fn hash_meets_target(hash_le: &[u8; 32], target_le: &[u8; 32]) -> bool {
    stratum_local::check_target(hash_le, target_le)
}
