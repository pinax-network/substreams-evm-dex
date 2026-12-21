//! Receipts for direct EulerSwap executions on Unichain. Trade fixtures keep
//! the unrelated V4 log in both transactions that include two direct swaps.
mod common;

use std::collections::BTreeMap;

use common::{bytes, logs, receipt};
use dex_venue_swaps::{eth::TransactionTraceStatus, pb, project, project_on, Venue};
use serde_json::Value;
use substreams::Hex;

const MANAGER: &str = "1f98400000000000000000000000000000000004";

fn captures() -> Value {
    serde_json::from_str(include_str!("fixtures/unichain-euler.json")).unwrap()
}

#[test]
fn direct_euler_replays_all_fifteen_net_swaps_from_seven_verified_initializations() {
    replay(&captures(), 7, 13, 15);
}

fn additional() -> Value {
    serde_json::from_str(include_str!("fixtures/unichain-euler-extra.json")).unwrap()
}

#[test]
fn ten_more_euler_initializations_resolve_forty_four_direct_and_two_manager_swaps() {
    replay(&additional(), 10, 40, 46);
}

fn replay(cases: &Value, pools: usize, transactions: usize, swaps: usize) {
    let mut prior = BTreeMap::new();
    for sample in cases["creations"].as_array().unwrap() {
        let mut init = receipt(sample);
        let state = project(&init, |_| None).unwrap();
        assert_eq!(state.pools.len(), 1);
        assert!(state.events.transactions.is_empty());
        prior.extend(state.pools);
        init.number -= 1;
        assert!(project(&init, |_| None).unwrap().pools.is_empty());
        init.number += 1;
        logs(&mut init)[0].topics[1][31] ^= 1;
        assert!(project(&init, |_| None).unwrap().pools.is_empty());
    }
    assert_eq!(prior.len(), pools);
    let trades = cases["trades"].as_array().unwrap();
    assert_eq!(trades.len(), transactions);
    let mut count = 0;
    for sample in trades {
        let trade = receipt(sample);
        assert!(project(&trade, |_| None).unwrap().events.transactions.is_empty());
        for chain in [1, 56, 8453] {
            assert!(project_on(chain, &trade, |_, key| prior.get(key).cloned())
                .unwrap()
                .events
                .transactions
                .is_empty());
        }
        let events = project(&trade, |key| prior.get(key).cloned()).unwrap().events;
        let [tx] = events.transactions.as_slice() else { panic!("single transaction") };
        assert_eq!(tx.hash, trade.transaction_traces[0].hash);
        let rows = sample["expected"].as_array().unwrap();
        assert_eq!(tx.logs.len(), rows.len());
        for (log, expected) in tx.logs.iter().zip(rows) {
            assert_eq!(u64::from(log.block_index), expected["block_index"]);
            let raw = trade.transaction_traces[0]
                .receipt
                .logs
                .iter()
                .find(|l| l.block_index == log.block_index)
                .unwrap();
            assert_eq!(log.address, raw.address);
            assert_eq!(log.data, raw.data);
            let Some(pb::log::Log::Swap(s)) = &log.log else { panic!("swap") };
            assert_eq!(s.protocol.to_i32(), Venue::Eulerswap as i32);
            assert_eq!(Hex::encode(&s.factory), MANAGER);
            assert_eq!(s.pool, bytes(&expected["pool_id"]));
            assert_eq!(s.user, trade.transaction_traces[0].from);
            assert_eq!(s.input_token, bytes(&expected["input_token"]));
            assert_eq!(s.output_token, bytes(&expected["output_token"]));
            assert_eq!(s.input_amount, expected["input_amount"]);
            assert_eq!(s.output_amount, expected["output_amount"]);
            count += 1;
        }
    }
    assert_eq!(count, swaps);
}

#[test]
fn direct_euler_rejects_foreign_pools_and_ambiguous_or_failed_execution() {
    let cases = captures();
    let init = receipt(&cases["creations"][2]);
    let mut prior = project(&init, |_| None).unwrap().pools;
    let valid = receipt(&cases["trades"][0]);
    let lookup = |key: &[u8]| prior.get(key).cloned();
    assert_eq!(project(&valid, lookup).unwrap().events.transactions.len(), 1);
    let mut early = valid.clone();
    early.number = init.number - 1;
    assert!(project(&early, lookup).unwrap().events.transactions.is_empty());
    let mut failed = valid.clone();
    failed.transaction_traces[0].status = TransactionTraceStatus::Failed.into();
    assert!(project(&failed, lookup).unwrap().events.transactions.is_empty());
    for mutate in [
        (|l: &mut dex_venue_swaps::eth::Log| l.address[0] ^= 1) as fn(&mut dex_venue_swaps::eth::Log),
        |l| l.topics[2][12..].fill(0),
        |l| l.topics[2][12..].copy_from_slice(&Hex::decode(MANAGER).unwrap()),
        |l| l.data[..32].fill(0),
        |l| l.data[63] = 1,
        |l| l.data.truncate(160),
    ] {
        let mut block = valid.clone();
        mutate(&mut logs(&mut block)[0]);
        assert!(project(&block, lookup).unwrap().events.transactions.is_empty());
    }
    prior.values_mut().next().unwrap().factory[0] ^= 1;
    assert!(project(&valid, |k| prior.get(k).cloned()).unwrap().events.transactions.is_empty());
}

#[test]
fn euler_manager_and_direct_legs_are_exclusive_but_independent_swaps_survive() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/unichain.json")).unwrap();
    let pools = project(&receipt(&cases["create_euler"]), |_| None).unwrap().pools;
    let lookup = |key: &[u8]| pools.get(key).cloned();
    let mut block = receipt(&cases["euler"]);
    let events = project(&block, lookup).unwrap().events;
    assert_eq!(events.transactions[0].logs.len(), 1);
    assert_eq!(events.transactions[0].logs[0].block_index, 22);
    // A different recipient next to the same pool's zero anchor gives
    // conflicting evidence, even when the manager sender also differs.
    logs(&mut block)[0].topics[2][31] ^= 1;
    assert!(project(&block, lookup).unwrap().events.transactions.is_empty());
    logs(&mut block)[1].topics[2][31] ^= 1;
    assert!(project(&block, lookup).unwrap().events.transactions.is_empty());
    for mutate in [
        (|l: &mut dex_venue_swaps::eth::Log| l.topics[1][31] ^= 1) as fn(&mut dex_venue_swaps::eth::Log),
        |l| l.block_index += 1,
        |l| {
            l.data[31] = 1;
            l.data[32..64].fill(0xff);
        },
    ] {
        let mut independent = block.clone();
        mutate(&mut logs(&mut independent)[1]);
        let events = project(&independent, lookup).unwrap().events;
        let [direct] = events.transactions[0].logs.as_slice() else {
            panic!("only the direct execution belongs to the venue package")
        };
        assert_eq!(direct.block_index, 21);
    }
}

#[test]
fn manager_only_euler_rejects_a_direct_payment_even_at_a_registered_pool() {
    let cases = additional();
    let sample = cases["trades"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tx| tx["logs"][1]["address"] == format!("0x{MANAGER}"))
        .unwrap();
    let mut block = receipt(sample);
    let pool_id = &logs(&mut block)[1].topics[1];
    let init = cases["creations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| bytes(&r["logs"][0]["topics"][1]) == *pool_id)
        .unwrap();
    let prior = project(&receipt(init), |_| None).unwrap().pools;
    let lookup = |key: &[u8]| prior.get(key).cloned();
    assert_eq!(project(&block, lookup).unwrap().events.transactions.len(), 1);
    logs(&mut block).truncate(1);
    logs(&mut block)[0].topics[2][31] ^= 1;
    assert!(project(&block, lookup).unwrap().events.transactions.is_empty());
}
