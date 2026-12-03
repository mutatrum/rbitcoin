use rbitcoin_primitives::{TableKind, SCHEMA_VERSION, STORE_MAGIC};
use rbitcoin_store::error::StoreError;
use rbitcoin_store::file::{
    encode_leading_header, handle_pwrite_all, TableFile, FILE_HEADER_LEN, TRAILING_FOOTER_LEN,
};
use rbitcoin_store::testutil::TempDir;
use std::io::Write;

/// The leading header is 16 bytes. Reopen reads the logical length from it.
/// A file shorter than that header still fails before any field is read.
#[test]
fn leading_logical_survives_open() {
    let dir = TempDir::labeled("leading-logical").unwrap();
    let path = dir.path().join("txout");
    let logical = FILE_HEADER_LEN as u64 + 24;
    {
        let f = TableFile::create(&path, TableKind::TxOut).unwrap();
        f.set_logical_len(logical).unwrap();
        assert_eq!(f.logical_len(), logical);
    }
    let opened = TableFile::open(&path, TableKind::TxOut).unwrap();
    assert_eq!(opened.logical_len(), logical);

    let short = dir.path().join("short");
    std::fs::write(&short, [0u8; 8]).unwrap();
    assert!(matches!(
        TableFile::open(&short, TableKind::TxOut),
        Err(StoreError::Io { .. })
    ));
}

/// The trailer is 32 bytes at the published end. The data length is the
/// logical field minus that trailer. A short file stays corrupt.
#[test]
fn trailing_footer_names_the_data_len() {
    let dir = TempDir::labeled("trailing-logical").unwrap();
    let path = dir.path().join("txout");
    let data = 1000u64;
    let logical = data + TRAILING_FOOTER_LEN as u64;
    {
        let f = TableFile::create_trailing_header(&path, TableKind::TxOut).unwrap();
        f.ensure_capacity(logical).unwrap();
        f.set_logical_len(logical).unwrap();
    }
    let (_path, got) = TableFile::trailing_footer_data_bytes(&path, TableKind::TxOut).unwrap();
    assert_eq!(got, data);
    let (opened, _) = TableFile::open_trailing_header_from_end(&path, TableKind::TxOut).unwrap();
    assert_eq!(opened.logical_len(), logical);

    let short = dir.path().join("short");
    std::fs::write(&short, b"tiny").unwrap();
    assert!(matches!(
        TableFile::trailing_footer_data_bytes(&short, TableKind::TxOut),
        Err(StoreError::Corrupt("trailing-header table short"))
    ));
}

/// Footer bytes for a trailing-header table. `file_len` must be at least the
/// trailer so the short-file arm is not the one that fires.
fn trailing_file(kind: TableKind, logical: u64, file_len: usize) -> Vec<u8> {
    let mut raw = vec![0u8; file_len];
    let mut footer = [0u8; TRAILING_FOOTER_LEN];
    footer[0..4].copy_from_slice(&STORE_MAGIC);
    footer[4..6].copy_from_slice(&SCHEMA_VERSION.to_le_bytes());
    footer[6..8].copy_from_slice(&kind.as_u16().to_le_bytes());
    footer[8..16].copy_from_slice(&logical.to_le_bytes());
    let start = file_len - TRAILING_FOOTER_LEN;
    raw[start..].copy_from_slice(&footer);
    raw
}

/// Trailing logical vs file length: a long enough file with a bad logical,
/// empty data (`logical ==` trailer), and slack past the trailer. A tiny file
/// never builds this compare.
#[test]
fn trailing_footer_rejects_a_bad_logical_on_a_long_file() {
    let dir = TempDir::labeled("trailing-logical-cells").unwrap();
    let kind = TableKind::TxOut;
    let file_len = 64usize;
    let trailer = TRAILING_FOOTER_LEN as u64;

    let too_small = dir.path().join("small-logical");
    std::fs::write(&too_small, trailing_file(kind, 16, file_len)).unwrap();
    assert!(matches!(
        TableFile::trailing_footer_data_bytes(&too_small, kind),
        Err(StoreError::Corrupt("trailing-header logical length"))
    ));

    let too_big = dir.path().join("big-logical");
    std::fs::write(&too_big, trailing_file(kind, 100, file_len)).unwrap();
    assert!(matches!(
        TableFile::trailing_footer_data_bytes(&too_big, kind),
        Err(StoreError::Corrupt("trailing-header logical length"))
    ));

    let empty = dir.path().join("empty-data");
    std::fs::write(&empty, trailing_file(kind, trailer, file_len)).unwrap();
    let (_, data) = TableFile::trailing_footer_data_bytes(&empty, kind).unwrap();
    assert_eq!(data, 0);

    let slack = dir.path().join("slack");
    std::fs::write(&slack, trailing_file(kind, 48, 80)).unwrap();
    let (_, data) = TableFile::trailing_footer_data_bytes(&slack, kind).unwrap();
    assert_eq!(data, 16);
}

/// A leading HWM below the 16-byte header is clamped to the header, not left
/// as a short logical. Equality with the header is already a valid length.
#[test]
fn leading_logical_below_the_header_clamps_to_the_header() {
    let dir = TempDir::labeled("leading-logical-clamp").unwrap();
    let path = dir.path().join("txout");
    let mut raw = encode_leading_header(TableKind::TxOut, 8).to_vec();
    raw.resize(32, 0);
    std::fs::write(&path, &raw).unwrap();
    let opened = TableFile::open(&path, TableKind::TxOut).unwrap();
    assert_eq!(opened.logical_len(), FILE_HEADER_LEN as u64);
}

/// `with_bytes` allows a range strictly inside the published end and refuses
/// one past it. A range that lands exactly on the end does not distinguish
/// `>` from `<`.
#[test]
fn with_bytes_inside_the_published_end() {
    let dir = TempDir::labeled("with-bytes-inside").unwrap();
    let path = dir.path().join("txout");
    let f = TableFile::create(&path, TableKind::TxOut).unwrap();
    let payload = [0xABu8; 64];
    f.write_at(FILE_HEADER_LEN as u64, &payload).unwrap();
    f.with_bytes(FILE_HEADER_LEN as u64, 8, |b| {
        assert_eq!(b, &payload[..8]);
    })
    .unwrap();
    assert!(matches!(
        f.with_bytes(FILE_HEADER_LEN as u64, 10_000, |_| ()),
        Err(StoreError::Corrupt(_))
    ));
}

/// A complete pwrite is visible at the offset it was given. A write on a
/// directory fd is an IO error whose raw os error is the positive errno.
#[test]
fn handle_pwrite_all_lands_or_returns_a_positive_errno() {
    let dir = TempDir::labeled("handle-pwrite").unwrap();
    let path = dir.path().join("blob");
    {
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(&[0u8; 32]).unwrap();
    }
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    handle_pwrite_all(&f, &path, 8, b"abcd").unwrap();
    drop(f);
    let got = std::fs::read(&path).unwrap();
    assert_eq!(&got[8..12], b"abcd");

    let ro = std::fs::File::open(&path).unwrap();
    match handle_pwrite_all(&ro, &path, 0, b"nope") {
        Err(StoreError::Io { source, .. }) => {
            let n = source.raw_os_error().expect("os errno");
            assert!(
                n > 0,
                "negated errno must be stored as a positive os error, got {n}"
            );
        }
        other => panic!("read-only pwrite must be Io, got {other:?}"),
    }
}

/// `publish_end` at the current length is already covered: it must not take
/// the high-water persist. A failed persist would surface if `end > cur`
/// became `>=`.
#[test]
fn publish_end_at_the_current_length_skips_hwm() {
    let dir = TempDir::labeled("publish-end-eq").unwrap();
    let path = dir.path().join("txout");
    let f = TableFile::create(&path, TableKind::TxOut).unwrap();
    let end = f.logical_len();
    let handle = f.io_handle();
    struct Disarm(rbitcoin_store::io_handle::IoHandle);
    impl Drop for Disarm {
        fn drop(&mut self) {
            rbitcoin_store::io_handle::disarm_pwrite(self.0);
        }
    }
    rbitcoin_store::io_handle::arm_fail_hwm_pwrites(handle, 1);
    let _disarm = Disarm(handle);
    assert!(
        f.publish_end(end, true),
        "an already-covered end must not persist"
    );
}

/// A store table: an empty `meta` beside it, so the write probe reports
/// the class it computes instead of `FIXTURE`.
fn store_dir(label: &str) -> TempDir {
    let dir = TempDir::labeled(label).unwrap();
    std::fs::write(dir.path().join("meta"), b"").unwrap();
    dir
}

/// A synced trailing table of `data` bytes at `path`.
fn synced_trailing(path: &std::path::Path, data: u64) -> TableFile {
    let f = TableFile::create_trailing_header(path, TableKind::HashHead).unwrap();
    let logical = data + TRAILING_FOOTER_LEN as u64;
    f.ensure_capacity(logical).unwrap();
    f.set_logical_len(logical).unwrap();
    f.write_at(0, &[0x11; 8]).unwrap();
    f.flush().unwrap();
    f
}

/// A trailing table built elsewhere and renamed into place is new to this
/// process. Its footer is its durable end, so an in-place write below it
/// is one the write probe classifies (`ONE_SECTOR` here), not an append
/// past zero.
#[test]
fn reopened_trailing_table_writes_below_its_footer() {
    let dir = store_dir("trailing-reopen");
    let built = dir.path().join("built");
    let path = dir.path().join("probe-reopen.tail");
    drop(synced_trailing(&built, 4096));
    std::fs::rename(&built, &path).unwrap();
    let (f, _) = TableFile::open_trailing_header_from_end(&path, TableKind::HashHead).unwrap();
    f.write_at(16, &[0x5a; 32]).unwrap();
    let mut got = [0u8; 32];
    f.pread_all(16, &mut got).unwrap();
    assert_eq!(got, [0x5a; 32]);
}

/// `set_trailing_ext` rewrites a synced footer at the same length. The
/// write probe classifies that rewrite by its sectors (`ONE_SECTOR` here)
/// instead of skipping it as a length that did not grow.
#[test]
fn trailing_ext_rewrites_the_footer_in_place() {
    let dir = store_dir("trailing-ext");
    let path = dir.path().join("probe-ext.tail");
    let mut f = synced_trailing(&path, 4096);
    let ext = [0x7e; 16];
    f.set_trailing_ext(ext).unwrap();
    f.flush().unwrap();
    drop(f);
    let (_, got) = TableFile::open_trailing_header_from_end(&path, TableKind::HashHead).unwrap();
    assert_eq!(got, ext);
}
