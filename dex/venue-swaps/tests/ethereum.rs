//! Ethereum creation and execution pairs from public receipts. Keep the full
//! pool key and original log index, including in receipts with extra fills.

mod common;

use buffa::Message;
use common::{bytes, logs, receipt};
use dex_venue_swaps::{
    eth::{Block, TransactionTraceStatus},
    pb, project_on, Projection,
};
use serde_json::Value;

fn cases() -> Value {
    serde_json::from_str(include_str!("fixtures/ethereum.json")).unwrap()
}

fn fresh(block: &Block) -> Projection {
    project_on(1, block, |_, _| None).unwrap()
}

fn replay(created: &Projection, block: &Block) -> pb::Events {
    project_on(1, block, |id, key| {
        assert_eq!(id, 1);
        created.pools.get(key).cloned()
    })
    .unwrap()
    .events
}

fn one(events: &pb::Events) -> &pb::Swap {
    let [tx] = events.transactions.as_slice() else {
        panic!("expected a single transaction")
    };
    let [log] = tx.logs.as_slice() else {
        panic!("expected a single terminal execution")
    };
    let Some(pb::log::Log::Swap(s)) = &log.log else { panic!("expected a swap") };
    s
}

#[test]
fn projects_real_creations_and_trade_amounts_from_twelve_deployments() {
    let data = cases();
    let deployments = data.as_object().unwrap();
    assert_eq!(deployments.len(), 12);
    for (name, case) in deployments {
        let init = receipt(&case["create"]);
        let swap = receipt(&case["swap"]);
        let origin = &swap.transaction_traces[0];
        let raw = origin.receipt.logs.last().unwrap();
        let factory = &init.transaction_traces[0].receipt.logs[0].address;
        let expected = &case["expected"];
        let key = bytes(&expected["pool"]);
        let assets = expected["assets"].as_array().unwrap().iter().map(bytes).collect::<Vec<_>>();
        let created = fresh(&init);
        assert_eq!(created.pools.len(), 1, "{name}");
        assert_eq!(created.pools[&key].tokens, assets, "{name}");
        assert_eq!(&created.pools[&key].factory, factory, "{name}");
        assert!(created.events.transactions.is_empty());
        let events = replay(&created, &swap);
        assert_eq!(pb::Events::decode_from_slice(&events.encode_to_vec()).unwrap(), events);
        assert_eq!(events.transactions.len(), 1, "{name}");
        let row = one(&events);
        let tx = &events.transactions[0];
        assert_eq!(tx.hash, origin.hash);
        assert_eq!(tx.logs[0].block_index, raw.block_index, "{name}");
        assert_eq!(tx.logs[0].address, raw.address);
        assert_eq!(tx.logs[0].topics, raw.topics);
        assert_eq!(tx.logs[0].data, raw.data);
        assert_eq!(row.protocol.to_i32(), case["protocol"].as_i64().unwrap() as i32, "{name}");
        assert_eq!(&row.factory, factory);
        assert_eq!(row.pool, key);
        assert_eq!(row.user, origin.from);
        assert_eq!(row.input_token, bytes(&expected["input_token"]), "{name}");
        assert_eq!(row.input_amount, expected["input_amount"], "{name}");
        assert_eq!(row.output_token, bytes(&expected["output_token"]), "{name}");
        assert_eq!(row.output_amount, expected["output_amount"], "{name}");
    }
}

#[test]
fn enforces_each_activation_and_skips_foreign_or_missing_evidence() {
    for (name, case) in cases().as_object().unwrap() {
        let start = case["start"].as_u64().unwrap();
        let mut init = receipt(&case["create"]);
        let mut swap = receipt(&case["swap"]);
        let created = fresh(&init);
        assert!(fresh(&swap).events.transactions.is_empty(), "{name}");
        for chain in [56, 130, 8453] {
            assert!(project_on(chain, &init, |_, _| None).unwrap().pools.is_empty(), "{name}");
            assert!(
                project_on(chain, &swap, |_, key| created.pools.get(key).cloned())
                    .unwrap()
                    .events
                    .transactions
                    .is_empty(),
                "{name}"
            );
        }
        init.number = start - 1;
        swap.number = start - 1;
        assert!(fresh(&init).pools.is_empty(), "{name}");
        assert!(replay(&created, &swap).transactions.is_empty(), "{name}");
        init.number = start;
        swap.number = start;
        assert_eq!(fresh(&init).pools.len(), 1, "{name}");
        assert_eq!(replay(&created, &swap).transactions.len(), 1, "{name}");
        logs(&mut init)[0].address[0] ^= 1;
        assert!(fresh(&init).pools.is_empty(), "{name}");
        logs(&mut swap).last_mut().unwrap().address[0] ^= 1;
        assert!(replay(&created, &swap).transactions.is_empty(), "{name}");
    }
}

#[test]
fn rejects_malformed_and_reverted_receipts_for_every_new_deployment() {
    for (name, case) in cases().as_object().unwrap() {
        let mut init = receipt(&case["create"]);
        let mut swap = receipt(&case["swap"]);
        let created = fresh(&init);
        init.transaction_traces[0].status = TransactionTraceStatus::Failed.into();
        swap.transaction_traces[0].status = TransactionTraceStatus::Failed.into();
        assert!(fresh(&init).pools.is_empty(), "{name}");
        assert!(replay(&created, &swap).transactions.is_empty(), "{name}");
        let mut init = receipt(&case["create"]);
        let mut swap = receipt(&case["swap"]);
        logs(&mut init).last_mut().unwrap().data.push(0);
        logs(&mut swap).last_mut().unwrap().data.pop();
        assert!(fresh(&init).pools.is_empty(), "{name}");
        assert!(replay(&created, &swap).transactions.is_empty(), "{name}");
        let mut swap = receipt(&case["swap"]);
        logs(&mut swap).last_mut().unwrap().data.fill(0);
        assert!(replay(&created, &swap).transactions.is_empty(), "{name}");
    }
}

#[test]
fn earlier_valid_creation_wins_across_receipts_and_inside_the_same_block() {
    let mut init = receipt(&cases()["metric"]["create"]);
    let tx = receipt(&cases()["metric"]["swap"]);
    let pool = fresh(&init);
    let mut row = tx.transaction_traces[0].receipt.logs.last().unwrap().clone();
    let mut original = logs(&mut init)[0].clone();
    let mut conflicting = original.clone();
    conflicting.topics.swap(2, 3);
    let mut pre = row.clone();
    pre.block_index = 0;
    original.block_index = 1;
    conflicting.block_index = 2;
    row.block_index = 3;
    *logs(&mut init) = vec![pre, original, conflicting.clone(), row];
    let out = fresh(&init);
    assert_eq!(out.pools, pool.pools);
    assert_eq!(one(&out.events).input_token, bytes(&cases()["metric"]["expected"]["input_token"]));
    assert_eq!(out.events.transactions[0].logs[0].block_index, 3);
    *logs(&mut init) = vec![conflicting];
    let out = project_on(1, &init, |_, key| pool.pools.get(key).cloned()).unwrap();
    assert!(out.pools.is_empty());
}

#[test]
fn vault_requires_complete_same_receipt_registration_and_registered_tokens() {
    let case = &cases()["balancer_v2"];
    let mut init = receipt(&case["create"]);
    let registered = fresh(&init);
    let mut split = init.clone();
    logs(&mut init).pop();
    logs(&mut split).remove(0);
    init.transaction_traces.extend(split.transaction_traces);
    assert!(fresh(&init).pools.is_empty());
    let mut foreign = receipt(&case["create"]);
    logs(&mut foreign)[1].topics[1][31] ^= 1;
    assert!(fresh(&foreign).pools.is_empty());
    let mut mismatched = receipt(&case["create"]);
    logs(&mut mismatched)[0].data[31] = 1; // valid specialization but disagrees with the packed ID
    assert!(fresh(&mismatched).pools.is_empty());
    for topic in 1..=3 {
        let mut trade = receipt(&case["swap"]);
        logs(&mut trade)[0].topics[topic][31] ^= 1;
        assert!(replay(&registered, &trade).transactions.is_empty());
    }
}

#[test]
fn skips_unapproved_deployers_inconsistent_factories_and_foreign_tokens() {
    let data = cases();
    let mut init = receipt(&data["supernova"]["create"]);
    logs(&mut init)[0].topics[1][31] ^= 1;
    assert!(fresh(&init).pools.is_empty());
    let mut init = receipt(&data["metric"]["create"]);
    logs(&mut init)[0].data[63] ^= 1;
    assert!(fresh(&init).pools.is_empty());
    for name in ["dpp", "dsp", "dvm"] {
        let init = fresh(&receipt(&data[name]["create"]));
        let mut swap = receipt(&data[name]["swap"]);
        logs(&mut swap)[0].data[31] ^= 1;
        assert!(replay(&init, &swap).transactions.is_empty());
    }
}

#[test]
fn rejects_invalid_indices_and_accepts_third_coin_at_its_original_index() {
    let data = cases();
    let case = &data["tricrypto"];
    let init = fresh(&receipt(&case["create"]));
    let mut trade = receipt(&case["swap"]);
    logs(&mut trade)[0].data[31] = 2;
    assert_eq!(one(&replay(&init, &trade)).input_token, bytes(&case["expected"]["assets"][2]));
    for index in [0, 3, u8::MAX] {
        logs(&mut trade)[0].data[31] = index;
        assert!(replay(&init, &trade).transactions.is_empty());
    }
    logs(&mut trade)[0].data[..32].fill(0xff);
    assert!(replay(&init, &trade).transactions.is_empty());
}

#[test]
fn metric_rejects_ambiguous_deltas_and_supports_both_directions() {
    let data = cases();
    let case = &data["metric"];
    let init = fresh(&receipt(&case["create"]));
    let mut trade = receipt(&case["swap"]);
    for (a, b) in [(0, 0), (0, -2), (1, 0), (1, 2), (-1, -2), (i128::MAX, i128::MIN), (i128::MIN, i128::MAX)] {
        let packed = &mut logs(&mut trade).last_mut().unwrap().data[32..64];
        packed[..16].copy_from_slice(&a.to_be_bytes());
        packed[16..].copy_from_slice(&b.to_be_bytes());
        let events = replay(&init, &trade);
        if a.signum() * b.signum() != -1 {
            assert!(events.transactions.is_empty());
        } else {
            let swap = one(&events);
            assert_eq!(swap.input_token, bytes(&case["expected"]["assets"][usize::from(a < 0)]));
            assert_eq!(swap.input_amount, i128::MAX.to_string());
            assert_eq!(swap.output_amount, i128::MIN.unsigned_abs().to_string());
        }
    }
}

#[test]
fn metric_preserves_reverse_numeric_order_without_reinterpreting_deltas() {
    let data = cases();
    let case = &data["metric"];
    // Model pools whose token0 has the higher address, keeping both deltas.
    let mut init = receipt(&case["create"]);
    logs(&mut init)[0].topics.swap(2, 3);
    let created = fresh(&init);
    let expected = &case["expected"];
    let tokens = &created.pools[&bytes(&expected["pool"])].tokens;
    assert!(tokens[0] > tokens[1]);
    let events = replay(&created, &receipt(&case["swap"]));
    let row = one(&events);
    assert_eq!(row.input_token, bytes(&expected["output_token"]));
    assert_eq!(row.output_token, bytes(&expected["input_token"]));
    assert_eq!(row.input_amount, expected["input_amount"]);
    assert_eq!(row.output_amount, expected["output_amount"]);
}

#[test]
fn maverick_uses_executed_amounts_in_either_exact_mode() {
    let data = cases();
    let case = &data["maverick"];
    let created = fresh(&receipt(&case["create"]));
    let mut trade = receipt(&case["swap"]);
    let expected = replay(&created, &trade);
    let raw = &mut logs(&mut trade)[0].data;
    raw[95] ^= 1; // different requested amount
    raw[159] = 1; // exact output
    assert_eq!(one(&replay(&created, &trade)), one(&expected));
    logs(&mut trade)[0].data[127] = 0; // token B in
    let actual = replay(&created, &trade);
    assert_eq!(one(&actual).input_token, one(&expected).output_token);
    assert_eq!(one(&actual).output_token, one(&expected).input_token);
    assert_eq!(one(&actual).input_amount, one(&expected).input_amount);
    assert_eq!(one(&actual).output_amount, one(&expected).output_amount);
}

#[test]
fn goliath_route_requires_the_reviewed_emitter_and_never_registers_a_pool() {
    let case: Value = serde_json::from_str(include_str!("fixtures/ethereum-goliath.json")).unwrap();
    let mut block = receipt(&case);
    let projection = project_on(1, &block, |_, _| panic!("a route has no pool lookup")).unwrap();
    assert!(projection.pools.is_empty());
    let s = one(&projection.events);
    let tx = &projection.events.transactions[0];
    // A different emitter uses the same layout at 2549 in this receipt.
    assert_eq!(tx.logs[0].block_index, 2546);
    assert_eq!(s.protocol.to_i32(), 33);
    assert_eq!(s.factory, tx.logs[0].address);
    assert_eq!(s.pool, s.factory);
    assert_eq!(tx.from, block.transaction_traces[0].from);
    assert_eq!(s.user, substreams::hex!("a245f2b9165a2f90cfba0ee52f80eb0a3f2a4328"));
    assert_eq!(s.input_token, substreams::hex!("c02aaa39b223fe8d0a0e5c4f27ead9083c756cc2"));
    assert_eq!(s.output_token, substreams::hex!("a0b86991c6218b36c1d19d4a2e9eb0ce3606eb48"));
    assert_eq!(s.input_amount, "850741160645822720");
    assert_eq!(s.output_amount, "1222187563");
    for chain in [56, 130, 8453] {
        assert!(project_on(chain, &block, |_, _| None).unwrap().events.transactions.is_empty());
    }
    block.number = 26_122_995;
    assert!(fresh(&block).events.transactions.is_empty());
    block.number += 1;
    assert_eq!(fresh(&block).events.transactions.len(), 1);
    for mutate in [
        (|l: &mut dex_venue_swaps::eth::Log| l.address[0] ^= 1) as fn(&mut dex_venue_swaps::eth::Log),
        |l| l.data[..32].fill(0),
        |l| l.data[32..64].fill(0),
        |l| l.topics[3] = l.topics[2].clone(),
        |l| l.topics[2].fill(0),
        |l| l.topics[3].fill(0),
        |l| l.data.truncate(64),
    ] {
        let mut invalid = block.clone();
        mutate(&mut logs(&mut invalid)[2]);
        assert!(fresh(&invalid).events.transactions.is_empty());
    }
    block.transaction_traces[0].status = TransactionTraceStatus::Failed.into();
    assert!(fresh(&block).events.transactions.is_empty());
}
