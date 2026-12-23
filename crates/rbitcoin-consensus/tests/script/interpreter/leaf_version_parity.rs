//! Leaf version 0xc2 is BIP342 with a larger element cap and two more key
//! types (bip-tapscript-c2). Everything else must run exactly as in 0xc0, so
//! these tests run one script under both versions and compare all it leaves
//! behind. `tapscript_element_cap_follows_the_leaf_version` pins the cap.

use std::collections::HashSet;
use std::slice;

use bitcoin::absolute::LockTime;
use bitcoin::consensus::encode::serialize;
use bitcoin::hashes::Hash;
use bitcoin::key::TapTweak;
use bitcoin::script::Script;
use bitcoin::secp256k1::{Keypair, Message, Secp256k1, SecretKey};
use bitcoin::sighash::{Annex, Prevouts, SighashCache, TapSighashType};
use bitcoin::taproot::TapNodeHash;
use bitcoin::transaction::Version;
use bitcoin::{Amount, OutPoint, ScriptBuf, Sequence, Transaction, TxOut, Witness};
use rbitcoin_consensus::block::{ScriptCheckJob, ScriptVerifyFlags};
use rbitcoin_consensus::script::crypto::TapSpentHashes;
use rbitcoin_consensus::script::interpreter::*;
use rbitcoin_consensus::script::p2tr::{tapleaf_hash, TAPSCRIPT_C2_LEAF, TAPSCRIPT_LEAF};
use rbitcoin_consensus::script::stack_item::StackItem;
use rbitcoin_consensus::script::verify_input;
use rbitcoin_consensus::testutil::{op_true_out, tx_in_out, tx_out, tx_v2};

/// A transaction whose lock time and sequence are above the small numbers the
/// scripts push, so OP_CHECKLOCKTIMEVERIFY and OP_CHECKSEQUENCEVERIFY can pass.
fn spending_tx() -> Transaction {
    let mut tx = tx_v2(
        vec![tx_in_out(OutPoint::null(), Sequence(100))],
        vec![op_true_out(1)],
    );
    tx.input[0].previous_output.vout = 0;
    tx.lock_time = LockTime::from_consensus(100);
    tx
}

/// All that a script leaves behind.
#[derive(Debug, PartialEq)]
struct Trace {
    result: Result<bool, String>,
    stack: Vec<Vec<u8>>,
    weight_left: i64,
    codeseparator_pos: u32,
}

fn trace(tx: &Transaction, version: SigVersion, script: &[u8], init: &[Vec<u8>]) -> Trace {
    let script = Script::from_bytes(script);
    let ctx = EvalContext::new(tx, 0, Amount::from_sat(1), script, version);
    ctx.validation_weight_left.set(120);
    let mut stack = init.iter().map(|i| StackItem::borrowed(i)).collect();
    let result = eval_script(script, &mut stack, &ctx).map_err(|e| e.to_string());
    Trace {
        result,
        stack: stack.iter().map(|i| i.to_vec()).collect(),
        weight_left: ctx.validation_weight_left.get(),
        codeseparator_pos: ctx.codeseparator_pos.get(),
    }
}

/// Run `script` under both leaf versions, and return the trace they share.
fn same_trace(tx: &Transaction, script: &[u8], init: &[Vec<u8>]) -> Trace {
    let c0 = trace(tx, SigVersion::TapScript, script, init);
    let c2 = trace(tx, SigVersion::TapScriptC2, script, init);
    assert_eq!(c0, c2, "script {script:02x?} on {init:02x?}");
    c0
}

/// Every opcode byte, executed on stacks of 0 to 7 elements of several kinds,
/// and in a branch that is not taken.
#[test]
fn every_opcode_runs_the_same_in_both_leaf_versions() {
    let tx = spending_tx();
    let kinds: [fn(u8) -> Vec<u8>; 6] = [
        |i| vec![7 - i],
        |_| vec![1],
        |_| vec![],
        |i| vec![0x81 + i],
        |i| vec![i; 32],
        |i| vec![i; 520],
    ];
    let mut never_ran = Vec::new();
    for op in 0..=u8::MAX {
        let script: &[u8] = match op {
            0x63 | 0x64 => &[op, 0x51, 0x67, 0x52, 0x68],
            0x6c => &[0x6b, op],
            0x67 | 0x68 => &[0x51, 0x63, op, 0x68][..if op == 0x67 { 4 } else { 3 }],
            _ => &[op],
        };
        let mut ran = false;
        for kind in kinds {
            for depth in 0..8 {
                let init: Vec<_> = (0..depth).map(kind).collect();
                ran |= same_trace(&tx, script, &init).result.is_ok();
            }
        }
        same_trace(&tx, &[0x00, 0x63, op, 0x68], &[]);
        if !ran {
            never_ran.push(op);
        }
    }
    // Pushes cut short, VERIF, VERNOTIF, RETURN, the two CHECKMULTISIGs and
    // the undefined 0xff. Any other opcode was compared where it succeeds.
    let mut expected: Vec<u8> = (0x01..=0x4e).collect();
    expected.extend([0x65, 0x66, 0x6a, 0xae, 0xaf, 0xff]);
    assert_eq!(never_ran, expected);
}

/// Each side of every timelock condition: equal, above and below, heights and
/// times, the disable flag in the script and in the input, a final sequence,
/// and a version that has no relative locks.
#[test]
fn timelocks_run_the_same_in_both_leaf_versions() {
    const TIME: u32 = 1 << 22;
    const DISABLED: u32 = 1 << 31;
    let lock_times = [100, 500_000_100];
    let sequences = [100, TIME | 100, DISABLED | 100, u32::MAX];
    let mut operands = vec![vec![], vec![0x81], vec![0, 0, 0, 0, 0, 1]];
    for limit in lock_times.into_iter().chain(sequences) {
        for n in [limit - 1, limit, limit.wrapping_add(1)] {
            // Five bytes, so that no value is negative.
            operands.push([&n.to_le_bytes()[..], &[0]].concat());
        }
    }
    for op in [0xb1, 0xb2] {
        let mut results = HashSet::new();
        for version in [Version::ONE, Version::TWO] {
            for lock_time in lock_times {
                for sequence in sequences {
                    let mut tx = spending_tx();
                    tx.version = version;
                    tx.lock_time = LockTime::from_consensus(lock_time);
                    tx.input[0].sequence = Sequence(sequence);
                    for operand in &operands {
                        results.insert(same_trace(&tx, &[op], slice::from_ref(operand)).result);
                    }
                }
            }
        }
        // Success, and each way to fail: the number's size and sign, then for
        // CLTV the type, value and sequence, and for CSV the version and value.
        assert_eq!(results.len(), if op == 0xb1 { 6 } else { 5 }, "{results:?}");
    }
}

/// Opcodes in combination: a fixed sequence of generated scripts.
#[test]
fn generated_scripts_run_the_same_in_both_leaf_versions() {
    let tx = spending_tx();
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut below = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as usize % n
    };
    // No 48- or 66-byte element: as a key it is meant to differ.
    const SIZES: [usize; 12] = [1, 2, 4, 5, 20, 32, 33, 64, 65, 75, 255, 520];
    let mut completed = 0;
    for _ in 0..6000 {
        let mut item = || match below(8) {
            0 => vec![],
            1 => vec![0x80],
            2 => vec![0x81],
            3 => vec![0; SIZES[below(SIZES.len())]],
            4 => vec![below(256) as u8; SIZES[below(SIZES.len())]],
            _ => vec![1 + below(6) as u8],
        };
        let init: Vec<_> = (0..4).map(|_| item()).collect();
        let pushes: Vec<_> = (0..4).map(|_| item()).collect();
        let mut script = Vec::new();
        for push in &pushes {
            for _ in 0..below(4) {
                // OP_1NEGATE to OP_CHECKSIGADD, less those that always end a script.
                let op = 0x4f + below(0xbb - 0x4f) as u8;
                if !matches!(op, 0x50 | 0x62 | 0x65 | 0x66 | 0x6a | 0x7e..=0x81 | 0x83..=0x86
                    | 0x89 | 0x8a | 0x8d | 0x8e | 0x95..=0x99 | 0xae | 0xaf)
                {
                    script.push(op);
                }
            }
            // Every push form that can hold the element.
            let len = push.len();
            match below(4) {
                0 if len <= 75 => script.push(len as u8),
                1 if len <= 255 => script.extend([0x4c, len as u8]),
                2 => {
                    script.push(0x4e);
                    script.extend((len as u32).to_le_bytes());
                }
                _ => {
                    script.push(0x4d);
                    script.extend((len as u16).to_le_bytes());
                }
            }
            script.extend(push);
        }
        completed += usize::from(same_trace(&tx, &script, &init).result.is_ok());
    }
    assert!(completed > 1000, "only {completed} scripts ran to the end");
}

/// BIP342's limits that 0xc2 keeps, and those it lifted that stay lifted.
#[test]
fn stack_and_script_limits_are_the_same_in_both_leaf_versions() {
    let tx = spending_tx();
    let ones = |n| vec![vec![1]; n];
    assert!(same_trace(&tx, &[0x61], &ones(1000)).result.is_ok());
    assert!(same_trace(&tx, &[0x61], &ones(1001)).result.is_err());
    assert!(same_trace(&tx, &[0x51], &ones(999)).result.is_ok());
    assert!(same_trace(&tx, &[0x51], &ones(1000)).result.is_err());
    // The altstack counts too.
    assert!(same_trace(&tx, &[0x6b, 0x51], &ones(1000)).result.is_err());
    assert!(same_trace(&tx, &[0x61; 10_001], &[]).result.is_ok());
    // OP_SUCCESSx comes before the limits and before a push that is cut short.
    for script in [&[0x50][..], &[0x50, 0x05, 0x01]] {
        for init in [ones(1001), vec![vec![1; 6001]]] {
            assert_eq!(same_trace(&tx, script, &init).result, Ok(false));
        }
    }
    assert!(same_trace(&tx, &[0x05, 0x50], &[]).result.is_err());
}

/// The key lengths that differ are SHRINCS's 48 and P-521's 66, and only with
/// a signature to check.
#[test]
fn only_48_and_66_byte_keys_differ_between_the_leaf_versions() {
    let tx = spending_tx();
    for op in [0xac, 0xad, 0xba] {
        for (sig, expected) in [(vec![], vec![]), (vec![1], vec![48, 66])] {
            let differ: Vec<usize> = (0..=520)
                .filter(|&len| {
                    let mut init = vec![sig.clone(), vec![2; len]];
                    if op == 0xba {
                        init.insert(1, vec![1]);
                    }
                    trace(&tx, SigVersion::TapScript, &[op], &init)
                        != trace(&tx, SigVersion::TapScriptC2, &[op], &init)
                })
                .collect();
            assert_eq!(differ, expected, "opcode {op:#x}, signature {sig:?}");
        }
    }
}

const LEAVES: [u8; 2] = [TAPSCRIPT_LEAF, TAPSCRIPT_C2_LEAF];

#[derive(Clone, Copy, Debug)]
enum Kind {
    P2tr,
    P2mr,
}

/// An output of `kind` with the single leaf `script`, and the control block.
fn output(kind: Kind, leaf: u8, script: &[u8]) -> (TxOut, Vec<u8>) {
    let root = tapleaf_hash(leaf, Script::from_bytes(script));
    let (version, program, control) = match kind {
        Kind::P2mr => (0x52, root.to_byte_array(), vec![leaf | 1]),
        Kind::P2tr => {
            let internal = key().x_only_public_key().0;
            let (output, parity) =
                internal.tap_tweak(&Secp256k1::new(), Some(TapNodeHash::from(root)));
            let mut control = vec![leaf | parity.to_u8()];
            control.extend(internal.serialize());
            (0x51, output.to_x_only_public_key().serialize(), control)
        }
    };
    let spk = [&[version, 0x20][..], &program].concat();
    (tx_out(1000, ScriptBuf::from(spk)), control)
}

/// Spend an output with `script` in `tx` through `verify_input`, as block
/// connect does.
fn spend(
    mut tx: Transaction,
    (kind, leaf, script): (Kind, u8, &[u8]),
    init: &[Vec<u8>],
    annex: Option<&[u8]>,
) -> Result<(), String> {
    let (spent, control) = output(kind, leaf, script);
    tx.input[0].witness = witness(script, init, control, annex);
    let mut flags = ScriptVerifyFlags::buried(true, true, true, true, true);
    flags.p2mr_active = true;
    flags.tapscript_c2_active = true;
    let job = ScriptCheckJob::try_new(vec![spent], tx, flags).expect("job");
    let index = job.inputs().next().expect("one input");
    let (value, spk) = job.prevout_parts(index).expect("prevout");
    verify_input(
        &job,
        index,
        &job.tx,
        &mut None,
        job.pre().expect("precompute"),
        &TapSpentHashes::default(),
        Amount::from_sat(value),
        spk,
    )
    .map_err(|e| e.to_string())
}

fn witness(script: &[u8], init: &[Vec<u8>], control: Vec<u8>, annex: Option<&[u8]>) -> Witness {
    let mut items = init.to_vec();
    items.push(script.to_vec());
    items.push(control);
    items.extend(annex.map(<[u8]>::to_vec));
    Witness::from_slice(&items)
}

fn key() -> Keypair {
    Keypair::from_secret_key(&Secp256k1::new(), &SecretKey::from_slice(&[7; 32]).unwrap())
}

/// A BIP340 signature by [`key`] for a spend of `script` in `leaf`. The message
/// is rust-bitcoin's, and commits to the leaf version.
fn sign(
    (kind, leaf, script): (Kind, u8, &[u8]),
    codeseparator: u32,
    ty: TapSighashType,
    annex: Option<&[u8]>,
) -> Vec<u8> {
    let sighash = SighashCache::new(&spending_tx())
        .taproot_signature_hash(
            0,
            &Prevouts::All(&[output(kind, leaf, script).0]),
            annex.map(|a| Annex::new(a).unwrap()),
            Some((
                tapleaf_hash(leaf, Script::from_bytes(script)),
                codeseparator,
            )),
            ty,
        )
        .expect("sighash");
    let msg = Message::from_digest(sighash.to_byte_array());
    let sig = Secp256k1::new().sign_schnorr_no_aux_rand(&msg, &key());
    let mut sig = sig.as_ref().to_vec();
    if ty != TapSighashType::Default {
        sig.push(ty as u8);
    }
    sig
}

fn push_key(script: &mut Vec<u8>) {
    script.push(0x20);
    script.extend(key().x_only_public_key().0.serialize());
}

/// How a spend ends: one true element, or OP_SUCCESSx whatever is left. The
/// P2TR spends that fail have both parities in each leaf version.
#[test]
fn spends_end_the_same_in_both_leaf_versions() {
    type Case<'a> = (&'a [u8], &'a [Vec<u8>], Option<&'a str>);
    let cases: [Case<'_>; 9] = [
        (&[0x51], &[], None),
        (&[0x61], &[vec![0, 1]], None),
        (&[0x61], &[vec![0x80, 0]], None),
        (&[0x61], &[], Some("cleanstack")),
        (&[0x51], &[vec![1]], Some("cleanstack")),
        (&[0x61], &[vec![]], Some("script false")),
        (&[0x61], &[vec![0, 0x80]], Some("script false")),
        (&[0x50], &[], None),
        (&[0x50], &[vec![], vec![]], None),
    ];
    let mut controls = HashSet::new();
    for kind in [Kind::P2tr, Kind::P2mr] {
        for (script, init, error) in cases {
            for pad in 0..4 {
                // NOPs change the leaf hash, and with it the parity.
                let script = [&vec![0x61; pad][..], script].concat();
                let [c0, c2] = LEAVES.map(|leaf| {
                    // An unknown leaf version would accept these, so a failure
                    // shows that the control byte was read as `leaf`.
                    if matches!(kind, Kind::P2tr) && error.is_some() {
                        controls.insert(output(kind, leaf, &script).1[0]);
                    }
                    spend(spending_tx(), (kind, leaf, &script), init, None)
                });
                assert_eq!(c0, c2, "{kind:?} {script:02x?} {init:02x?}");
                match (c0, error) {
                    (Ok(()), None) => {}
                    (Err(e), Some(error)) if e.contains(error) => {}
                    (got, _) => panic!("{script:02x?} {init:02x?}: {got:?}, not {error:?}"),
                }
            }
        }
    }
    assert_eq!(controls, HashSet::from([0xc0, 0xc1, 0xc2, 0xc3]));
}

/// BIP340 signatures through the whole spend: each signature opcode, hash
/// type, annex and OP_CODESEPARATOR position, and what makes one invalid.
#[test]
fn bip340_signatures_check_the_same_in_both_leaf_versions() {
    let types = [
        TapSighashType::Default,
        TapSighashType::All,
        TapSighashType::None,
        TapSighashType::Single,
        TapSighashType::AllPlusAnyoneCanPay,
        TapSighashType::NonePlusAnyoneCanPay,
        TapSighashType::SinglePlusAnyoneCanPay,
    ];
    let cases: [(&[u8], &[u8], u32); 5] = [
        (&[], &[0xac], u32::MAX),
        (&[], &[0xad, 0x51], u32::MAX),
        (&[0x52], &[0xba, 0x53, 0x87], u32::MAX),
        (&[0x61, 0xab], &[0xac], 1),
        (&[0x00, 0x63, 0xab, 0x68], &[0xac], u32::MAX),
    ];
    for (before, after, codeseparator) in cases {
        let mut script = before.to_vec();
        push_key(&mut script);
        script.extend(after);
        for ty in types {
            for (kind, annex) in [
                (Kind::P2tr, None),
                (Kind::P2tr, Some(&[0x50, 0x01][..])),
                (Kind::P2mr, None),
                (Kind::P2mr, Some(&[0x50, 0x01])),
            ] {
                let [c0, c2] = LEAVES.map(|l| sign((kind, l, &script), codeseparator, ty, annex));
                let run = |leaf, sig: &[u8]| {
                    spend(spending_tx(), (kind, leaf, &script), &[sig.to_vec()], annex)
                };
                let name = format!("{kind:?} {script:02x?} {ty:?} {annex:?}");
                assert_eq!(run(LEAVES[0], &c0), Ok(()), "0xc0 {name}");
                assert_eq!(run(LEAVES[1], &c2), Ok(()), "0xc2 {name}");
                // Each fails alike: the other leaf's signature, a changed one,
                // an undefined hash type, an explicit 0x00, and a short one.
                let bad = |sig: &[u8], other: &[u8]| {
                    let mut flipped = sig.to_vec();
                    flipped[40] ^= 1;
                    let undefined = [&sig[..64], &[0x04]].concat();
                    let zero = [&sig[..64], &[0x00]].concat();
                    [other.to_vec(), flipped, undefined, zero, sig[..63].to_vec()]
                };
                for (i, (a, b)) in bad(&c0, &c2).iter().zip(&bad(&c2, &c0)).enumerate() {
                    let (a, b) = (run(LEAVES[0], a), run(LEAVES[1], b));
                    assert!(a.is_err(), "bad signature {i}: {name}");
                    assert_eq!(a, b, "bad signature {i}: {name}");
                }
                // SIGHASH_SINGLE has no message without an output to match.
                let [a, b] = [(LEAVES[0], &c0), (LEAVES[1], &c2)].map(|(leaf, sig)| {
                    let mut tx = spending_tx();
                    tx.output.clear();
                    let sig = [&sig[..64], &[0x03]].concat();
                    spend(tx, (kind, leaf, &script), &[sig], annex)
                });
                assert!(a.is_err(), "no output: {name}");
                assert_eq!(a, b, "no output: {name}");
            }
        }
    }
}

/// Thirteen checks cost 650: a witness of 600 bytes pays for them with the 50
/// that BIP342 adds, and one of 599 does not.
#[test]
fn bip340_checks_have_the_same_budget_in_both_leaf_versions() {
    // Drop the padding under the signature, which no signature commits to.
    let mut script = vec![0x7c, 0x75];
    push_key(&mut script);
    script.extend([0x6e, 0xad].repeat(12));
    script.push(0xac);
    for leaf in LEAVES {
        // The annex is part of the witness that pays.
        for annex in [None, Some(&[0x50; 40][..])] {
            let spent = (Kind::P2mr, leaf, &script[..]);
            let control = output(spent.0, leaf, &script).1;
            let sig = sign(spent, u32::MAX, TapSighashType::Default, annex);
            let run = |size: usize| {
                let init = (0..size)
                    .map(|pad| vec![vec![0; pad], sig.clone()])
                    .find(|init| {
                        serialize(&witness(&script, init, control.clone(), annex)).len() == size
                    })
                    .expect("padding for the size");
                spend(spending_tx(), spent, &init, annex)
            };
            assert_eq!(run(600), Ok(()), "leaf {leaf:#x} {annex:?}");
            let err = run(599).unwrap_err();
            assert!(err.contains("tapscript validation weight"), "{err}");
        }
    }
}
