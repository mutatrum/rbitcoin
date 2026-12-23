use bitcoin::script::Script;
use bitcoin::{Amount, OutPoint};
use rbitcoin_consensus::script::interpreter::*;
use rbitcoin_consensus::script::stack_item::{item_bytes_read, StackItem};

/// Every opcode that copies or moves an item leaves the pushed bytes where
/// the script has them: the stack holds the address of the push, not a copy.
#[test]
fn stack_opcodes_do_not_copy_pushed_bytes() {
    const PUSH: usize = 520;
    let tx = rbitcoin_consensus::testutil::tx_v2(
        vec![rbitcoin_consensus::testutil::tx_in_out_max(OutPoint::null())],
        vec![rbitcoin_consensus::testutil::op_true_out(1)],
    );
    let cases: [(&str, &[u8], usize); 15] = [
        ("push", &[], 6),
        ("TOALT FROMALT", &[0x6b, 0x6c], 6),
        ("2DUP", &[0x6e], 8),
        ("3DUP", &[0x6f], 9),
        ("2OVER", &[0x70], 8),
        ("2ROT", &[0x71], 6),
        ("2SWAP", &[0x72], 6),
        ("IFDUP", &[0x73], 7),
        ("DUP", &[0x76], 7),
        ("NIP", &[0x77], 5),
        ("OVER", &[0x78], 7),
        ("PICK", &[0x55, 0x79], 7),
        ("ROLL", &[0x55, 0x7a], 6),
        ("ROT SWAP", &[0x7b, 0x7c], 6),
        ("TUCK", &[0x7d], 7),
    ];
    for (name, ops, depth) in cases {
        let mut bytes = Vec::new();
        for fill in 1..=6u8 {
            bytes.extend([0x4d, 0x08, 0x02]);
            bytes.extend([fill; PUSH]);
        }
        bytes.extend(ops);
        let script = Script::from_bytes(&bytes);
        let ctx = EvalContext::new(&tx, 0, Amount::from_sat(1), script, SigVersion::TapScript);
        let mut stack = Vec::new();
        eval_script(script, &mut stack, &ctx).expect(name);
        assert_eq!(stack.len(), depth, "{name}");
        for item in &stack {
            let push = (usize::from(item[0]) - 1) * (3 + PUSH) + 3;
            assert_eq!(item.len(), PUSH, "{name}");
            assert_eq!(item.as_ptr(), bytes[push..].as_ptr(), "{name}: copied");
        }
    }
}

/// Work on a 6000-byte item is bounded by the bytes of the transaction, not
/// by how many opcodes read it: each kind of read happens once per item, and
/// every copy of the item shares the result.
#[test]
fn repeated_reads_of_a_large_item_do_no_new_work() {
    const LEN: usize = 6000;
    const ROUNDS: usize = 100;
    let tx = rbitcoin_consensus::testutil::tx_v2(
        vec![rbitcoin_consensus::testutil::tx_in_out_max(OutPoint::null())],
        vec![rbitcoin_consensus::testutil::op_true_out(1)],
    );
    // Falsy, and true only by the byte a scan reaches last.
    let zero = vec![0u8; LEN];
    let mut last_scanned = zero.clone();
    last_scanned[LEN - 2] = 1;
    let cases: [(&str, &[u8], &[u8]); 8] = [
        ("RIPEMD160", &[0x76, 0xa6, 0x75], &zero),
        ("SHA1", &[0x76, 0xa7, 0x75], &zero),
        ("SHA256", &[0x76, 0xa8, 0x75], &zero),
        ("HASH160", &[0x76, 0xa9, 0x75], &zero),
        ("HASH256", &[0x76, 0xaa, 0x75], &zero),
        (
            "SHA256, HASH160 and HASH256 share one pass",
            &[0x76, 0xa8, 0x75, 0x76, 0xa9, 0x75, 0x76, 0xaa, 0x75],
            &zero,
        ),
        ("IFDUP", &[0x73], &zero),
        ("VERIFY", &[0x76, 0x69], &last_scanned),
    ];
    for (name, round, item) in cases {
        let bytes = round.repeat(ROUNDS);
        let script = Script::from_bytes(&bytes);
        let ctx = EvalContext::new(&tx, 0, Amount::from_sat(1), script, SigVersion::TapScriptC2);
        let before = item_bytes_read();
        let mut stack = vec![StackItem::borrowed(item)];
        eval_script(script, &mut stack, &ctx).expect(name);
        assert_eq!(stack.len(), 1, "{name}");
        assert_eq!(&*stack[0], item, "{name}");
        let read = item_bytes_read() - before;
        // One truth scan and one hash of the item. HASH160 and HASH256 each
        // hash a 32-byte digest as well.
        let digests = 32 * 2 * ROUNDS;
        assert!(
            read <= (2 * LEN + digests) as u64,
            "{name}: read {read} bytes"
        );
    }
}

/// `OP_EQUAL` and `OP_EQUALVERIFY` on large items give the equality of their
/// bytes, wherever the items differ. Copies of one item are equal unread.
#[test]
fn large_items_compare_by_their_bytes() {
    // The opcode's verdict, and the item bytes it read.
    fn run<'a>(script: &'a Script, a: StackItem<'a>, b: StackItem<'a>) -> (bool, u64) {
        let tx = rbitcoin_consensus::testutil::tx_v2(
            vec![rbitcoin_consensus::testutil::tx_in_out_max(OutPoint::null())],
            vec![rbitcoin_consensus::testutil::op_true_out(1)],
        );
        let ctx = EvalContext::new(&tx, 0, Amount::from_sat(1), script, SigVersion::TapScriptC2);
        let mut stack = vec![a, b];
        let before = item_bytes_read();
        let ran = eval_script(script, &mut stack, &ctx).is_ok();
        // OP_EQUALVERIFY leaves nothing, OP_EQUAL its result.
        let equal = ran && stack.pop().is_none_or(|top| !top.is_empty());
        (equal, item_bytes_read() - before)
    }
    for op in [0x87u8, 0x88] {
        let script = [op];
        let script = Script::from_bytes(&script);
        for len in [521usize, 576, 6000] {
            let what = format!("op {op:#x}, {len} bytes");
            let item: Vec<u8> = (0..len).map(|i| i as u8).collect();
            let first = StackItem::borrowed(&item);
            let copy = run(script, first.clone(), first.clone());
            assert_eq!(copy, (true, 0), "{what}: a copy");
            let twin = item.clone();
            let (equal, _) = run(script, first.clone(), StackItem::borrowed(&twin));
            assert!(equal, "{what}: equal bytes");
            for at in 0..len {
                let mut other = item.clone();
                other[at] ^= 1 << (at % 8);
                let (equal, _) = run(script, first.clone(), StackItem::borrowed(&other));
                assert!(!equal, "{what}: byte {at} differs");
            }
            for shorter in [&item[1..], &item[..len - 1], &item[..520]] {
                let shorter = StackItem::borrowed(shorter);
                let (equal, _) = run(script, first.clone(), shorter.clone());
                assert!(!equal, "{what}: a shorter item on top");
                let (equal, _) = run(script, shorter, first.clone());
                assert!(!equal, "{what}: a shorter item below");
            }
        }
    }
}

/// A shared result is the opcode's result: each hash of a large item, first
/// and repeated, equals the digest of its bytes, and distinct items keep
/// distinct digests.
#[test]
fn large_item_hashes_match_their_digests() {
    use bitcoin::hashes::{hash160, ripemd160, sha1, sha256, sha256d, Hash};
    let tx = rbitcoin_consensus::testutil::tx_v2(
        vec![rbitcoin_consensus::testutil::tx_in_out_max(OutPoint::null())],
        vec![rbitcoin_consensus::testutil::op_true_out(1)],
    );
    type Digest = fn(&[u8]) -> Vec<u8>;
    let ops: [(u8, Digest); 5] = [
        (0xa6, |b| ripemd160::Hash::hash(b).to_byte_array().to_vec()),
        (0xa7, |b| sha1::Hash::hash(b).to_byte_array().to_vec()),
        (0xa8, |b| sha256::Hash::hash(b).to_byte_array().to_vec()),
        (0xa9, |b| hash160::Hash::hash(b).to_byte_array().to_vec()),
        (0xaa, |b| sha256d::Hash::hash(b).to_byte_array().to_vec()),
    ];
    // Each side of the 520-byte boundary, and the cap.
    for len in [520usize, 521, 6000] {
        let items = [vec![1u8; len], vec![2u8; len]];
        // Hash both items with every opcode, twice, onto the altstack.
        let mut bytes = Vec::new();
        let mut expected = Vec::new();
        for _ in 0..2 {
            for (op, digest) in ops {
                // 2DUP H TOALT H TOALT
                bytes.extend([0x6e, op, 0x6b, op, 0x6b]);
                expected.extend([digest(&items[1]), digest(&items[0])]);
            }
        }
        bytes.extend([0x6d]);
        bytes.extend([0x6c; 20]);
        expected.reverse();
        let script = Script::from_bytes(&bytes);
        let ctx = EvalContext::new(&tx, 0, Amount::from_sat(1), script, SigVersion::TapScriptC2);
        let mut stack = items.iter().map(|i| StackItem::borrowed(i)).collect();
        eval_script(script, &mut stack, &ctx).expect("hashes");
        let got: Vec<Vec<u8>> = stack.iter().map(|item| item.to_vec()).collect();
        assert_eq!(got, expected, "{len}-byte items");
    }
}
