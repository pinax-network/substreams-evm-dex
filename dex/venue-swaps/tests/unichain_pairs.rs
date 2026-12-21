//! Actual Unichain factory registrations and subsequent executions. Preserve the
//! traded Few wrappers on Ring and the full, unsorted asset order on Curve.
mod common;

use common::{bytes, logs, receipt};
use dex_venue_swaps::{eth::TransactionTraceStatus, pb, project, project_on, Venue};
use serde_json::Value;

fn pairs() -> Vec<Value> {
    serde_json::from_str(include_str!("fixtures/unichain-pairs.json")).unwrap()
}

#[test]
fn matches_velodrome_tricrypto_and_ring_receipts_to_their_first_factory_claim() {
    let mut counts = [0, 0, 0];
    for case in pairs() {
        let init = receipt(&case["creation"]);
        let created = project(&init, |_| None).unwrap().pools;
        let key = bytes(&case["pool"]);
        let lookup = |k: &[u8]| created.get(k).cloned();
        assert_eq!(created.len(), 1);
        assert_eq!(created[&key].factory, bytes(&case["factory"]));
        assert_eq!(created[&key].tokens, case["assets"].as_array().unwrap().iter().map(bytes).collect::<Vec<_>>());
        for capture in case["executions"].as_array().unwrap() {
            let trade = receipt(capture);
            let raw = &trade.transaction_traces[0];
            assert!(init.number < trade.number);
            assert!(project(&trade, |_| None).unwrap().events.transactions.is_empty());
            let projection = project(&trade, lookup).unwrap();
            let [tx] = projection.events.transactions.as_slice() else {
                panic!("one transaction")
            };
            let [log] = tx.logs.as_slice() else { panic!("one swap") };
            let Some(pb::log::Log::Swap(s)) = &log.log else { panic!("swap") };
            let expected = &capture["expected"];
            assert_eq!(tx.hash, raw.hash);
            assert_eq!(tx.from, raw.from);
            assert_eq!(log.block_index, raw.receipt.logs[0].block_index);
            assert_eq!(s.protocol.to_i32(), case["protocol"].as_i64().unwrap() as i32);
            assert_eq!(s.factory, created[&key].factory);
            assert_eq!(s.pool, key);
            assert_eq!(s.user, bytes(&expected["user"]));
            assert_eq!(s.input_token, bytes(&expected["input_token"]));
            assert_eq!(s.output_token, bytes(&expected["output_token"]));
            assert_eq!(s.input_amount, expected["input_amount"]);
            assert_eq!(s.output_amount, expected["output_amount"]);
            match s.protocol.to_i32() {
                31 => counts[0] += 1,
                24 => counts[1] += 1,
                32 => counts[2] += 1,
                _ => unreachable!(),
            }
        }
    }
    assert_eq!(counts, [4, 3, 2]);
}

#[test]
fn rejects_other_chains_early_deployments_wrong_emitters_and_malformed_logs() {
    for case in pairs() {
        let mut init = receipt(&case["creation"]);
        let mut trade = receipt(&case["executions"][0]);
        let pools = project(&init, |_| None).unwrap().pools;
        let lookup = |k: &[u8]| pools.get(k).cloned();
        for chain in [1, 56, 8453] {
            assert!(project_on(chain, &init, |_, _| None).unwrap().pools.is_empty());
            assert!(project_on(chain, &trade, |_, k| lookup(k)).unwrap().events.transactions.is_empty());
        }
        init.number = case["start"].as_u64().unwrap() - 1;
        trade.number = init.number;
        assert!(project(&init, |_| None).unwrap().pools.is_empty());
        assert!(project(&trade, lookup).unwrap().events.transactions.is_empty());
        init.number += 1;
        trade.number += 1;
        assert_eq!(project(&init, |_| None).unwrap().pools.len(), 1);
        assert_eq!(project(&trade, lookup).unwrap().events.transactions.len(), 1);
        for block in [&mut init, &mut trade] {
            let mut failed = block.clone();
            failed.transaction_traces[0].status = TransactionTraceStatus::Failed.into();
            let mut truncated = block.clone();
            logs(&mut truncated)[0].data.pop();
            logs(block)[0].address[0] ^= 1;
            for invalid in [&failed, &truncated, block] {
                assert!(project(invalid, |_| None).unwrap().pools.is_empty());
                assert!(project(invalid, lookup).unwrap().events.transactions.is_empty());
            }
        }
    }
}

#[test]
fn classic_ignores_later_claims_and_requires_one_nonzero_leg_on_each_side() {
    let case = &pairs()[0];
    assert_eq!(case["protocol"], Venue::VelodromeClassic as i32);
    let mut block = receipt(&case["creation"]);
    let mut trade = receipt(&case["executions"][0]);
    let first = logs(&mut block)[0].clone();
    let mut second = first.clone();
    second.topics[1][31] ^= 1;
    second.block_index = 2;
    let mut before = logs(&mut trade)[0].clone();
    before.block_index = 0;
    let mut after = before.clone();
    after.block_index = 3;
    let mut first = first;
    first.block_index = 1;
    *logs(&mut block) = vec![before, first, second, after];
    let projected = project(&block, |_| None).unwrap();
    let [row] = projected.events.transactions[0].logs.as_slice() else {
        panic!("only the later swap")
    };
    assert_eq!(row.block_index, 3);
    assert_eq!(projected.pools[&bytes(&case["pool"])].tokens[0], bytes(&case["assets"][0]));
    let lookup = |k: &[u8]| projected.pools.get(k).cloned();
    for offset in [63, 95] {
        let mut ambiguous = trade.clone();
        logs(&mut ambiguous)[0].data[offset] = 1;
        assert!(project(&ambiguous, lookup).unwrap().events.transactions.is_empty());
    }
    logs(&mut trade)[0].data[..32].fill(0);
    assert!(project(&trade, lookup).unwrap().events.transactions.is_empty());
    let mut creation = receipt(&case["creation"]);
    logs(&mut creation)[0].topics[3][31] = 2;
    assert!(project(&creation, |_| None).unwrap().pools.is_empty());
}

#[test]
fn classic_stable_and_volatile_pools_can_share_assets() {
    let case = &pairs()[0];
    let mut block = receipt(&case["creation"]);
    let volatile = logs(&mut block)[0].clone();
    let mut stable = volatile.clone();
    // Synthetic second deployment for this same pair, at a different address.
    stable.block_index += 1;
    stable.topics[3][31] = 1;
    stable.data[31] ^= 1;
    let mut swap = receipt(&case["executions"][0]);
    logs(&mut swap)[0].address[19] ^= 1;
    logs(&mut block).push(stable);
    let created = project(&block, |_| None).unwrap().pools;
    assert_eq!(created.len(), 2);
    let projection = project(&swap, |key| created.get(key).cloned()).unwrap();
    let log = &projection.events.transactions[0].logs[0];
    let Some(pb::log::Log::Swap(s)) = &log.log else { panic!("swap") };
    assert_ne!(s.pool, bytes(&case["pool"]));
    assert_eq!(s.pool, log.address);
    assert_eq!(s.input_token, bytes(&case["executions"][0]["expected"]["input_token"]));
}

fn launches() -> Vec<Value> {
    serde_json::from_str(include_str!("fixtures/unichain-dyorpump.json")).unwrap()
}

#[test]
fn launch_tokens_and_dyorswap_pairs_have_separate_keys_for_identical_assets() {
    let cases = launches();
    assert_eq!(cases.len(), 7);
    for case in cases {
        let init = receipt(&case["creation"]);
        let trade = receipt(&case["trade"]);
        let pool = bytes(&case["pool"]);
        let expected = &case["trade"]["expected"];
        let created = project(&init, |_| None).unwrap().pools;
        let lookup = |key: &[u8]| created.get(key).cloned();
        assert_eq!(created.len(), 2);
        let ordinary = created.iter().find(|(k, _)| **k != pool).unwrap();
        assert_eq!(created[&pool].tokens, case["assets"].as_array().unwrap().iter().map(bytes).collect::<Vec<_>>());
        assert_eq!(ordinary.1.tokens, created[&pool].tokens);
        assert_ne!(ordinary.1.factory, created[&pool].factory);
        assert!(project(&trade, |_| None).unwrap().events.transactions.is_empty());
        let projection = project(&trade, lookup).unwrap();
        let [log] = projection.events.transactions[0].logs.as_slice() else {
            panic!("single launch trade")
        };
        let Some(pb::log::Log::Swap(s)) = &log.log else { panic!("swap") };
        assert_eq!(log.block_index, trade.transaction_traces[0].receipt.logs[0].block_index);
        assert_eq!(s.protocol.to_i32(), 34);
        assert_eq!(s.factory, substreams::hex!("feb89bb9f7ad834c86d52985bc656cd333427ff8"));
        assert_eq!(s.pool, pool);
        assert_eq!(s.user, trade.transaction_traces[0].from);
        assert_eq!(s.input_token, bytes(&expected["input_token"]));
        assert_eq!(s.output_token, bytes(&expected["output_token"]));
        assert_eq!(s.input_amount, expected["input_amount"]);
        assert_eq!(s.output_amount, expected["output_amount"]);
        // A real second pair exists. A swap at that address must stay on DYORSwap.
        let mut secondary = trade.clone();
        logs(&mut secondary)[0].address = ordinary.0.clone();
        let other = project(&secondary, lookup).unwrap();
        let Some(pb::log::Log::Swap(other)) = &other.events.transactions[0].logs[0].log else {
            panic!("pair swap")
        };
        assert_eq!(other.protocol.to_i32(), Venue::DyorswapV2 as i32);
        assert_eq!(other.pool, *ordinary.0);
    }
}

#[test]
fn dyorpump_requires_its_factory_and_the_pair_to_be_one_of_its_tokens() {
    let case = &launches()[0];
    let mut init = receipt(&case["creation"]);
    logs(&mut init).remove(0);
    let mut trade = receipt(&case["trade"]);
    let mut pools = project(&init, |_| None).unwrap().pools;
    let lookup = |key: &[u8]| pools.get(key).cloned();
    for chain in [1, 56, 8453] {
        assert!(project_on(chain, &init, |_, _| None).unwrap().pools.is_empty());
        assert!(project_on(chain, &trade, |_, k| lookup(k)).unwrap().events.transactions.is_empty());
    }
    init.number = 7_818_035;
    trade.number = init.number;
    assert!(project(&init, |_| None).unwrap().pools.is_empty());
    assert!(project(&trade, lookup).unwrap().events.transactions.is_empty());
    init.number += 1;
    trade.number += 1;
    assert_eq!(project(&init, |_| None).unwrap().pools.len(), 1);
    assert_eq!(project(&trade, lookup).unwrap().events.transactions.len(), 1);
    logs(&mut init)[0].address[0] ^= 1;
    assert!(project(&init, |_| None).unwrap().pools.is_empty());
    logs(&mut init)[0].address[0] ^= 1;
    logs(&mut init)[0].data[31] ^= 1;
    assert!(project(&init, |_| None).unwrap().pools.is_empty());
    pools.values_mut().next().unwrap().tokens[1][19] ^= 1;
    assert!(project(&trade, |k| pools.get(k).cloned()).unwrap().events.transactions.is_empty());
}
