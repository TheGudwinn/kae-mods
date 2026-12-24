mod common;
use common::*;
use source2_model::kv3::{KvValue::*, parse};

/// Type 19 is a 32-bit number among the 4-byte values, not an 8-byte one.
#[test]
fn float32_is_read_from_its_four_bytes() {
    let mut by4 = vec![];
    by4.extend(2u32.to_le_bytes()); // strings
    by4.extend(2u32.to_le_bytes()); // fields of the object
    by4.extend(0u32.to_le_bytes()); // name of the first
    by4.extend(1.1f32.to_le_bytes());
    by4.extend(1u32.to_le_bytes()); // name of the second
    let by8 = 2.5f64.to_le_bytes();
    let block = kv3_v4(&[], &[], &by4, &by8, b"small\0big\0", &[9, 19, 5], &[]);
    assert_eq!(parse(&block).unwrap(), object([("small", Float(1.1f32 as f64)), ("big", Float(2.5))]));
}

#[test]
fn short_lists_of_float32_keep_their_order() {
    // type 24: the count is one byte, the items share a type
    let by4 = [&0u32.to_le_bytes()[..], &0.25f32.to_le_bytes(), &(-3f32).to_le_bytes(), &1e-7f32.to_le_bytes()].concat();
    let block = kv3_v4(&[3], &[], &by4, &[], b"", &[24, 19], &[]);
    assert_eq!(parse(&block).unwrap(), Array([0.25f32, -3.0, 1e-7].map(|v| Float(v as f64)).to_vec()));
}

#[test]
fn narrow_whole_numbers() {
    let by4 = [&0u32.to_le_bytes()[..], &5u32.to_le_bytes(), &(-7i32).to_le_bytes(), &u32::MAX.to_le_bytes()].concat();
    let block = kv3_v4(&[0xff], &(-2i16).to_le_bytes(), &by4, &[], b"", &[8, 11, 12, 20, 22, 16], &[]);
    assert_eq!(parse(&block).unwrap(), Array(vec![Int(-7), UInt(u32::MAX.into()), Int(-2), Int(-1), Int(1)]));
}

fn everything() -> source2_model::kv3::KvValue {
    object([
        ("nothing", Null),
        ("yes", Bool(true)),
        ("no", Bool(false)),
        ("name", text("Пример")),
        ("bytes", Binary(vec![1, 2, 3, 4, 5])),
        ("empty", Binary(vec![])),
        ("list", Array(vec![Int(-5), UInt(u64::MAX), Float(0.1), object([("deep", Array(vec![]))])])),
    ])
}

#[test]
fn values_of_every_kind_come_back() {
    assert_eq!(parse(&kv3(&everything())).unwrap(), everything());
}

#[test]
fn damaged_blocks_give_errors() {
    let block = kv3(&everything());
    for n in 0..block.len() {
        assert!(parse(&block[..n]).is_err(), "cut at {n}");
    }
    for b in damaged(&block, 1, 30_000) {
        parse(&b).ok();
    }
}

#[test]
fn endless_nesting_and_huge_counts_are_refused() {
    // lists in lists: a few bytes each
    let by4 = [&0u32.to_le_bytes()[..], &1u32.to_le_bytes().repeat(100_000)].concat();
    assert!(parse(&kv3_v4(&[], &[], &by4, &[], b"", &[8; 100_000], &[])).is_err());
    // four billion nulls
    let by4 = [0u32.to_le_bytes(), u32::MAX.to_le_bytes()].concat();
    assert!(parse(&kv3_v4(&[], &[], &by4, &[], b"", &[10, 1], &[])).is_err());
}
