//! Selected public Unichain receipt and creation logs. Only the logs needed
//! for each case are present. Preserve their original block-wide positions.

use std::collections::BTreeMap;

use buffa::Message;
use dex_venue_swaps::{
    eth::{Block, Log, TransactionReceipt, TransactionTrace, TransactionTraceStatus},
    pb, project, Pool, Venue,
};
use serde_json::Value;
use substreams::Hex;

fn bytes(v: &Value) -> Vec<u8> {
    Hex::decode(v.as_str().unwrap()).unwrap()
}

fn capture(name: &str) -> Block {
    let captures: Value = serde_json::from_str(include_str!("fixtures/unichain.json")).unwrap();
    let v = &captures[name];
    let logs = v["logs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| Log {
            block_index: l["block_index"].as_u64().unwrap().try_into().unwrap(),
            address: bytes(&l["address"]),
            topics: l["topics"].as_array().unwrap().iter().map(bytes).collect(),
            data: bytes(&l["data"]),
            ..Default::default()
        })
        .collect();
    Block {
        number: v["number"].as_u64().unwrap(),
        hash: bytes(&v["hash"]),
        transaction_traces: vec![TransactionTrace {
            status: TransactionTraceStatus::Succeeded.into(),
            hash: bytes(&v["tx_hash"]),
            from: v.get("tx_from").map(bytes).unwrap_or_default(),
            receipt: TransactionReceipt { logs, ..Default::default() }.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn registry() -> BTreeMap<Vec<u8>, Pool> {
    let mut prior = BTreeMap::new();
    for name in ["create_slipstream", "create_dyor_a", "create_dyor_b", "create_euler", "create_erc4626"] {
        let out = project(&capture(name), |key| prior.get(key).cloned()).unwrap();
        assert!(out.events.transactions.is_empty(), "{name}");
        assert_eq!(out.pools.len(), 1, "{name}");
        prior.extend(out.pools);
    }
    prior
}

fn logs(block: &mut Block) -> &mut Vec<Log> {
    &mut block.transaction_traces[0].receipt.as_option_mut().unwrap().logs
}

const USDC: &str = "078d782b760474a361dda0af3839290b0ef57ad6";
const USDT: &str = "9151434b16b9763660705744891fa906f660ecc5";
const WETH: &str = "4200000000000000000000000000000000000006";
const TOKEN: &str = "fe713ea2832575d963a4d702c5554d4d8721c8f5";
const MANAGER: &str = "1f98400000000000000000000000000000000004";
const VELO: &str = "04625b046c69577efc40e6c0bb83cdbafab5a55f";
const DYOR: &str = "6c86ab200661512fdbd27da4bb87df15609a2806";

#[test]
fn projects_exact_swaps_on_manager_or_factory_pool_indices() {
    let prior = registry();
    for (name, expected) in [
        (
            "slipstream",
            vec![(54, Venue::VelodromeSlipstream, VELO, USDC, "68907", WETH, "45277796229014")],
        ),
        (
            "dyor",
            vec![
                (15, Venue::DyorswapV2, DYOR, TOKEN, "104915788793600537379", WETH, "1750723823683"),
                (21, Venue::DyorswapV2, DYOR, USDT, "2499", TOKEN, "104915788793600537379"),
            ],
        ),
        ("euler", vec![(22, Venue::Eulerswap, MANAGER, USDT, "20642081", USDC, "20627900")]),
        (
            "multi_hook",
            vec![
                (73, Venue::Erc4626Hook, MANAGER, USDC, "6949808", USDT, "6955584"),
                (90, Venue::Eulerswap, MANAGER, USDC, "13899501", USDT, "13910607"),
            ],
        ),
    ] {
        let block = capture(name);
        let tx = &block.transaction_traces[0];
        let events = project(&block, |key| prior.get(key).cloned()).unwrap().events;
        assert_eq!(pb::Events::decode_from_slice(&events.encode_to_vec()).unwrap(), events);
        assert_eq!(events.transactions.len(), 1, "{name}");
        let output = &events.transactions[0];
        assert_eq!(output.hash, tx.hash);
        assert_eq!(output.logs.len(), expected.len(), "{name}");
        for (log, (index, venue, factory, input, amount_in, output, amount_out)) in output.logs.iter().zip(expected) {
            let raw = tx.receipt.logs.iter().find(|l| l.block_index == index).unwrap();
            assert_eq!(log.block_index, index);
            assert_eq!(log.data, raw.data);
            assert_eq!(log.address, raw.address);
            let Some(pb::log::Log::Swap(s)) = &log.log else { panic!("expected swap") };
            assert_eq!(s.protocol.to_i32(), venue as i32);
            assert_eq!(Hex::encode(&s.factory), factory);
            assert_eq!(&s.pool, if factory == MANAGER { &raw.topics[1] } else { &raw.address });
            assert_eq!(s.user, tx.from);
            assert_eq!(Hex::encode(&s.input_token), input);
            assert_eq!(s.input_amount, amount_in);
            assert_eq!(Hex::encode(&s.output_token), output);
            assert_eq!(s.output_amount, amount_out);
        }
    }
}

#[test]
fn unreviewed_pools_and_shared_signatures_do_not_establish_trust() {
    for (name, start) in [
        ("create_slipstream", 9_386_540),
        ("create_dyor_a", 626_917),
        ("create_euler", 25_219_201),
        ("create_erc4626", 44_361_746),
    ] {
        let mut block = capture(name);
        block.number = start - 1;
        assert!(project(&block, |_| None).unwrap().pools.is_empty());
        block.number = start;
        assert_eq!(project(&block, |_| None).unwrap().pools.len(), 1);
        logs(&mut block)[0].address[0] ^= 1;
        assert!(project(&block, |_| None).unwrap().pools.is_empty());
    }
    let mut init = capture("create_euler");
    logs(&mut init)[0].topics[2][31] ^= 1; // counterfeit currencies with the approved PoolId
    assert!(project(&init, |_| None).unwrap().pools.is_empty());
    assert!(project(&capture("create_wrap"), |_| None).unwrap().pools.is_empty());
    for name in ["slipstream", "dyor", "euler", "multi_hook"] {
        assert!(project(&capture(name), |_| None).unwrap().events.transactions.is_empty());
    }
    let prior = registry();
    assert!(project(&capture("wrap"), |k| prior.get(k).cloned()).unwrap().events.transactions.is_empty());
}

#[test]
fn slipstream_requires_factory_tick_spacing_range() {
    for spacing in [-1i32, 0, 1, 16_383, 16_384, 65_537] {
        let mut block = capture("create_slipstream");
        let topic = &mut logs(&mut block)[0].topics[3];
        topic.fill(if spacing < 0 { 0xff } else { 0 });
        topic[28..].copy_from_slice(&spacing.to_be_bytes());
        let out = project(&block, |_| None).unwrap();
        assert_eq!(out.pools.len(), usize::from((1..16_384).contains(&spacing)), "{spacing}");
    }
}

#[test]
fn pool_creation_is_first_writer_and_never_retroactive() {
    let mut block = capture("slipstream");
    let mut late = logs(&mut block)[0].clone();
    late.block_index = 57;
    let mut creation = logs(&mut capture("create_slipstream"))[0].clone();
    creation.block_index = 55;
    let mut change = creation.clone();
    change.block_index = 56;
    change.topics[1][31] ^= 1;
    logs(&mut block).extend([creation, change, late]);
    let first = project(&block, |_| None).unwrap();
    assert_eq!(first.pools.len(), 1);
    let [log] = &first.events.transactions[0].logs[..] else { panic!("one swap") };
    assert_eq!(log.block_index, 57);
    let Some(pb::log::Log::Swap(s)) = &log.log else { panic!("expected swap") };
    assert_eq!(Hex::encode(&s.input_token), USDC);
    let replay = project(&block, |k| first.pools.get(k).cloned()).unwrap();
    assert!(replay.pools.is_empty());
    assert_eq!(replay.events.transactions[0].logs.len(), 2);
}

#[test]
fn requires_adjacent_hook_in_same_transaction_and_zero_manager_deltas() {
    let prior = registry();
    let reject = |block: &Block| assert!(project(block, |k| prior.get(k).cloned()).unwrap().events.transactions.is_empty());
    let mut split = capture("euler");
    let mut second = split.clone();
    logs(&mut split).pop();
    logs(&mut second).remove(0);
    split.transaction_traces.extend(second.transaction_traces);
    reject(&split);
    for mutate in [
        (|l: &mut [Log]| l[0].block_index -= 1) as fn(&mut [Log]),
        |l| l[0].topics[1][31] ^= 1,
        |l| l[0].topics[2][31] ^= 1,
        |l| l[0].address[0] ^= 1,
        |l| l[0].data[31] = 1,  // two inputs
        |l| l[0].data[128] = 1, // malformed uint112
        |l| l[1].topics[1][31] ^= 1,
        |l| l[1].topics[2][31] ^= 1,
        |l| l[1].address[0] ^= 1,
        |l| l[1].data[31] = 1,
        |l| l[1].data[63] = 1,
        |l| l[1].data[160] = 1,
    ] {
        let mut block = capture("euler");
        mutate(logs(&mut block));
        reject(&block);
    }
    let mut unrelated = capture("multi_hook");
    logs(&mut unrelated).truncate(2);
    logs(&mut unrelated)[0].topics[1][31] ^= 1;
    reject(&unrelated);
}

#[test]
fn malformed_amounts_incomplete_and_reverted_inputs() {
    let prior = registry();
    for (name, offset) in [("slipstream", 0), ("dyor", 31), ("multi_hook", 0)] {
        let mut block = capture(name);
        logs(&mut block).truncate(if name == "multi_hook" { 2 } else { 1 });
        if name == "slipstream" {
            logs(&mut block)[0].data[..32].fill(0);
        } else {
            logs(&mut block)[0].data[offset] = 1;
        }
        assert!(project(&block, |k| prior.get(k).cloned()).unwrap().events.transactions.is_empty());
    }
    let mut block = capture("euler");
    logs(&mut block).reverse();
    assert!(project(&block, |_| None).is_err());
    block.transaction_traces[0].receipt = Default::default();
    assert!(project(&block, |_| None).is_err());
    let mut creation = capture("create_euler");
    creation.transaction_traces[0].status = TransactionTraceStatus::Failed.into();
    assert!(project(&creation, |_| None).unwrap().pools.is_empty());
}

#[test]
fn descriptor_only_adds_the_four_protocol_values() {
    let legacy = include_str!("../../../proto/v1/dex-swaps.proto");
    let expected = legacy.replace("  PROTOCOL_WOOFI = 14;", &format!(
        "  PROTOCOL_WOOFI = 14;\n  PROTOCOL_VELODROME_SLIPSTREAM = {};\n  PROTOCOL_DYORSWAP_V2 = {};\n  PROTOCOL_EULERSWAP = {};\n  PROTOCOL_ERC4626_HOOK = {};",
        Venue::VelodromeSlipstream as i32, Venue::DyorswapV2 as i32, Venue::Eulerswap as i32, Venue::Erc4626Hook as i32,
    ));
    assert_eq!(include_str!("../proto/dex-swaps.proto"), expected);
}
