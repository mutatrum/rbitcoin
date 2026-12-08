//! High-Bit prefix extranonce allocator with release quarantine (Spec §4.2).
//!
//! Re-exported from [`stratum_local::server::extranonce`].

pub use stratum_local::server::extranonce::{
    ExtranonceAllocator, ExtranonceLease, QUARANTINE_DURATION,
};
