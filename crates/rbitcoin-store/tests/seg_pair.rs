use rbitcoin_primitives::TableKind;
use rbitcoin_store::file::FILE_HEADER_LEN;
use rbitcoin_store::seg_pair::SegDirs;
use rbitcoin_store::testutil::TempDir;

/// Neighborhood of `SegDirs::open` first_slot accumulation.
#[test]
fn seg_dirs_open_accumulates_first_slot() {
    let dir = TempDir::labeled("seg-pair").unwrap();
    let idx = dir.path().join("idx");
    let body = dir.path().join("body");
    std::fs::create_dir_all(&idx).unwrap();
    std::fs::create_dir_all(&body).unwrap();
    let dirs = SegDirs::new(idx, body, TableKind::ArrayLink);
    let a = dirs.create(0, 0).unwrap();
    a.idx.set_logical_len(FILE_HEADER_LEN as u64 + 16).unwrap();
    a.idx.flush().unwrap();
    drop(a);
    let b = dirs.create(1, 0).unwrap();
    b.idx.set_logical_len(FILE_HEADER_LEN as u64 + 8).unwrap();
    b.idx.flush().unwrap();
    drop(b);
    let segs = dirs.open(8).unwrap();
    assert_eq!(segs.len(), 2);
    assert_eq!(segs[0].first_slot, 0);
    assert_eq!(segs[0].n_slots, 2);
    assert_eq!(segs[1].first_slot, 2);
}
