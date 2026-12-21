//! Selected public EVM receipt and creation logs. Only the logs needed
//! for each case are present. Preserve their original block-wide positions.

mod common;

use common::{bytes, logs, receipt};
use std::collections::BTreeMap;

use buffa::Message;
use dex_venue_swaps::{
    eth::{Block, Log, TransactionTraceStatus},
    pb, project, project_on, Pool, Venue,
};
use serde_json::Value;
use substreams::Hex;

fn capture(name: &str) -> Block {
    let captures: Value = serde_json::from_str(include_str!("fixtures/unichain.json")).unwrap();
    receipt(&captures[name])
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
fn malformed_creation_and_hook_logs_cannot_register_or_settle() {
    let prior = registry();
    for name in ["create_slipstream", "euler", "multi_hook"] {
        for mutate in [
            (|l: &mut Log| l.topics[0][0] ^= 1) as fn(&mut Log),
            |l| l.topics[2][0] = 1, // noncanonical indexed address
            |l| l.topics[1].push(0),
            |l| l.data.truncate(l.data.len() - 1),
            |l| l.data.extend([0; 32]),
        ] {
            let mut block = capture(name);
            let event_index = usize::from(name == "multi_hook"); // skip the ERC-4626 input transfer
            logs(&mut block).truncate(event_index + 2);
            mutate(&mut logs(&mut block)[event_index]);
            let result = project(&block, |key| match name {
                "create_slipstream" => None,
                _ => prior.get(key).cloned(),
            })
            .unwrap();
            assert!(result.pools.is_empty() && result.events.transactions.is_empty(), "{name}");
        }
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
    let mut unrelated = erc4626();
    logs(&mut unrelated)[1].topics[1][31] ^= 1;
    reject(&unrelated);
}

// Preserve the transfer, HookSwap and manager anchor. Omit the later EulerSwap.
fn erc4626() -> Block {
    let mut block = capture("multi_hook");
    logs(&mut block).truncate(3);
    block
}

#[test]
fn erc4626_direction_comes_from_the_transfer_in_both_swap_modes() {
    let prior = registry();
    // The first case is the capture. Vary the transferred token and signs
    // independently to exercise the hook's other three code paths.
    for (amount0, amount1) in [(6_949_808i128, -6_955_584i128), (-6_949_808, 6_955_584)] {
        for (token_in, value, token_out, expected) in [(USDC, 6_949_808u64, USDT, "6955584"), (USDT, 6_955_584, USDC, "6949808")] {
            let mut block = erc4626();
            let raw = logs(&mut block);
            raw[0].address = Hex::decode(token_in).unwrap();
            raw[0].data[24..].copy_from_slice(&value.to_be_bytes());
            for (word, amount) in raw[1].data.as_chunks_mut::<32>().0.iter_mut().zip([amount0, amount1]) {
                word.fill(if amount < 0 { 0xff } else { 0 });
                word[16..].copy_from_slice(&amount.to_be_bytes());
            }
            let events = project(&block, |k| prior.get(k).cloned()).unwrap().events;
            let [log] = events.transactions[0].logs.as_slice() else {
                panic!("one hook swap")
            };
            let Some(pb::log::Log::Swap(s)) = &log.log else { panic!("expected swap") };
            assert_eq!(log.block_index, 73);
            assert_eq!(Hex::encode(&s.input_token), token_in);
            assert_eq!(s.input_amount, value.to_string());
            assert_eq!(Hex::encode(&s.output_token), token_out);
            assert_eq!(s.output_amount, expected);
        }
    }
}

#[test]
fn erc4626_requires_unique_matching_transfer_evidence_per_call() {
    let prior = registry();
    let project_events = |block: &Block| project(block, |k| prior.get(k).cloned()).unwrap().events;
    for mutate in [
        (|l: &mut Log| l.address[0] ^= 1) as fn(&mut Log),
        |l| l.topics[0][0] ^= 1,
        |l| l.topics[1][31] ^= 1,
        |l| l.topics[2][31] ^= 1,
        |l| l.topics[2][0] = 1,
        |l| l.data[31] ^= 1,
    ] {
        let mut block = erc4626();
        mutate(&mut logs(&mut block)[0]);
        assert!(project_events(&block).transactions.is_empty());
    }

    let mut split = erc4626();
    let mut second = split.clone();
    logs(&mut split).truncate(1);
    logs(&mut second).remove(0);
    split.transaction_traces.extend(second.transaction_traces);
    assert!(project_events(&split).transactions.is_empty());

    // The same manager also sent vault shares to the hook at log 59.
    // Only another transfer of a pool currency makes the input ambiguous.
    const WRAPPER: &str = "65323296e6abb90bc5214f550f3f578882358d49";
    let expected = project_events(&erc4626());
    for token in [WRAPPER, USDC, USDT] {
        let mut block = erc4626();
        let mut other = logs(&mut block)[0].clone();
        other.block_index = 59;
        other.address = Hex::decode(token).unwrap();
        other.data[24..].copy_from_slice(&6_955_585u64.to_be_bytes());
        logs(&mut block).insert(1, other);
        if token == WRAPPER {
            assert_eq!(project_events(&block), expected);
        } else {
            assert!(project_events(&block).transactions.is_empty());
        }
    }

    let mut repeated = erc4626();
    let mut next = logs(&mut repeated).clone();
    for log in &mut next {
        log.block_index += 100;
    }
    logs(&mut repeated).extend_from_slice(&next[1..]);
    let events = project_events(&repeated);
    assert_eq!(events.transactions[0].logs.len(), 1);
    assert_eq!(events.transactions[0].logs[0].block_index, 73);
    logs(&mut repeated).insert(3, next.remove(0));
    let events = project_events(&repeated);
    assert_eq!(events.transactions[0].logs.len(), 2);
    assert_eq!(events.transactions[0].logs[1].block_index, 173);
}

#[test]
fn malformed_amounts_incomplete_and_reverted_inputs() {
    let prior = registry();
    for (name, offset) in [("slipstream", 0), ("dyor", 31), ("multi_hook", 0)] {
        let mut block = capture(name);
        let event_index = usize::from(name == "multi_hook");
        logs(&mut block).truncate(if name == "multi_hook" { 3 } else { 1 });
        if name == "slipstream" {
            logs(&mut block)[0].data[..32].fill(0);
        } else {
            logs(&mut block)[event_index].data[offset] = 1;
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
fn descriptor_only_adds_the_venue_protocol_values() {
    let legacy = include_str!("../../../proto/v1/dex-swaps.proto");
    let extra = [
        ("VELODROME_SLIPSTREAM", Venue::VelodromeSlipstream),
        ("DYORSWAP_V2", Venue::DyorswapV2),
        ("EULERSWAP", Venue::Eulerswap),
        ("ERC4626_HOOK", Venue::Erc4626Hook),
        ("AERO_SLIPSTREAM", Venue::AeroSlipstream),
        ("AERODROME_SLIPSTREAM", Venue::AerodromeSlipstream),
        ("PANCAKESWAP_V3", Venue::PancakeswapV3),
        ("SUPERNOVA_ALGEBRA", Venue::SupernovaAlgebra),
        ("METRIC", Venue::Metric),
        ("CURVE_CRYPTO_NG", Venue::CurveCryptoNg),
        ("BALANCER_V1", Venue::BalancerV1),
        ("BALANCER_V2", Venue::BalancerV2),
        ("FLUID", Venue::Fluid),
        ("DODO_V2", Venue::DodoV2),
        ("MAVERICK_V2", Venue::MaverickV2),
        ("ALGEBRA", Venue::Algebra),
        ("VELODROME_CLASSIC", Venue::VelodromeClassic),
        ("RING_V2", Venue::RingV2),
        ("GOLIATH", Venue::Goliath),
        ("DYORPUMP", Venue::DyorPump),
    ]
    .into_iter()
    .map(|(name, venue)| format!("  PROTOCOL_{name} = {};", venue as i32))
    .collect::<Vec<_>>()
    .join("\n");
    let expected = legacy.replace("  PROTOCOL_WOOFI = 14;", &format!("  PROTOCOL_WOOFI = 14;\n{extra}"));
    assert_eq!(include_str!("../proto/dex-swaps.proto"), expected);
}

#[test]
fn slipstream_first_code_and_attribution_are_specific_to_each_chain() {
    // Exercise each first-code boundary with synthetic deployments of a
    // captured pair. The identical pool address stresses registry isolation.
    for (chain, factory, start, venue) in [
        (1, "f4fd2e6c5b60c5b365cd1b96dd6245e6d60414c2", 26_238_245, Venue::AeroSlipstream),
        (8453, "5e7bb104d84c7cb9b682aac2f3d509f5f406809a", 13_843_704, Venue::AerodromeSlipstream),
        (8453, "ade65c38cd4849adba595a4323a8c7ddfe89716a", 36_953_918, Venue::AerodromeSlipstream),
        (8453, "9cb220581b91b0c83223012fe69688b92ad07a76", 52_881_649, Venue::AeroSlipstream),
        (130, VELO, 9_386_540, Venue::VelodromeSlipstream),
    ] {
        let mut init = capture("create_slipstream");
        logs(&mut init)[0].address = Hex::decode(factory).unwrap();
        init.number = start - 1;
        assert!(project_on(chain, &init, |_, _| None).unwrap().pools.is_empty());
        init.number = start;
        let state = project_on(chain, &init, |_, _| None).unwrap();
        assert_eq!(state.chain_id, chain);
        assert_eq!(state.pools.len(), 1);
        let mut trade = capture("slipstream");
        trade.number = start - 1;
        let lookup = |id, k: &[u8]| {
            assert_eq!(id, chain);
            state.pools.get(k).cloned()
        };
        assert!(project_on(chain, &trade, lookup).unwrap().events.transactions.is_empty());
        trade.number = start;
        let out = project_on(chain, &trade, lookup).unwrap();
        let Some(pb::log::Log::Swap(s)) = &out.events.transactions[0].logs[0].log else {
            panic!("expected swap")
        };
        assert_eq!(s.protocol.to_i32(), venue as i32);
        assert_eq!(Hex::encode(&s.factory), factory);
        for other in [1, 56, 130, 8453].into_iter().filter(|id| *id != chain) {
            assert!(project_on(other, &init, |_, _| None).unwrap().pools.is_empty());
            // Even a buggy lookup returning a different chain's registry must
            // fail closed on the factory address.
            let wrong = project_on(other, &trade, |_, key| state.pools.get(key).cloned()).unwrap();
            assert!(wrong.events.transactions.is_empty());
        }
    }
}

#[test]
fn unknown_chains_fail_and_unichain_hooks_and_pairs_stay_local() {
    assert!(project_on(42161, &capture("create_slipstream"), |_, _| None).is_err());
    let prior = registry();
    for id in [1, 56, 8453] {
        for name in ["create_dyor_a", "create_euler", "create_erc4626", "dyor", "euler", "multi_hook"] {
            let out = project_on(id, &capture(name), |_, key| prior.get(key).cloned()).unwrap();
            assert!(out.events.transactions.is_empty() && out.pools.is_empty());
        }
    }
}

#[test]
fn captured_aero_and_aerodrome_deployments() {
    let captures: Value = serde_json::from_str(include_str!("fixtures/aero.json")).unwrap();
    let cases = captures.as_array().unwrap();
    assert_eq!(cases.len(), 4);
    check_captured_swaps(cases);
}

fn check_captured_swaps(cases: &[Value]) {
    for case in cases {
        let id = case["chain_id"].as_u64().unwrap();
        let init = receipt(&case["create"]);
        let trade = receipt(&case["swap"]);
        let created = project_on(id, &init, |_, _| None).unwrap();
        assert_eq!(created.pools.len(), 1);
        let results = project_on(id, &trade, |_, key| created.pools.get(key).cloned()).unwrap();
        let [tx] = results.events.transactions.as_slice() else { panic!("one tx") };
        assert_eq!(tx.hash, trade.transaction_traces[0].hash);
        let [log] = tx.logs.as_slice() else { panic!("one log") };
        let raw = &trade.transaction_traces[0].receipt.logs[0];
        assert_eq!(log.block_index, raw.block_index);
        let Some(pb::log::Log::Swap(s)) = &log.log else { panic!("expected swap") };
        let expected = &case["expected"];
        assert_eq!(s.protocol.to_i32(), case["protocol"].as_i64().unwrap() as i32);
        assert_eq!(s.factory, init.transaction_traces[0].receipt.logs[0].address);
        assert_eq!(s.pool, raw.address);
        assert_eq!(s.user, bytes(&expected["user"]));
        assert_eq!(s.input_token, bytes(&expected["input_token"]));
        assert_eq!(s.output_token, bytes(&expected["output_token"]));
        assert_eq!(s.input_amount, expected["input_amount"]);
        assert_eq!(s.output_amount, expected["output_amount"]);
    }
}

fn pancake() -> Vec<Value> {
    serde_json::from_str(include_str!("fixtures/pancake.json")).unwrap()
}

#[test]
fn captured_pancakeswap_v3_deployments_are_height_gated_and_isolated() {
    let cases = pancake();
    assert_eq!(cases.len(), 3);
    check_captured_swaps(&cases);
    for (chain, start) in [(1, 16_950_686), (8453, 2_912_007), (56, 26_956_207)] {
        let case = cases.iter().find(|c| c["chain_id"] == chain).unwrap();
        let mut init = receipt(&case["create"]);
        let mut trade = receipt(&case["swap"]);
        init.number = start - 1;
        assert!(project_on(chain, &init, |_, _| None).unwrap().pools.is_empty());
        init.number = start;
        let creation = project_on(chain, &init, |_, _| None).unwrap();
        assert_eq!(creation.pools.len(), 1);
        trade.number = start - 1;
        let lookup = |id, key: &[u8]| {
            assert_eq!(id, chain);
            creation.pools.get(key).cloned()
        };
        assert!(project_on(chain, &trade, lookup).unwrap().events.transactions.is_empty());
        trade.number = start;
        assert_eq!(project_on(chain, &trade, lookup).unwrap().events.transactions.len(), 1);
        assert!(project(&init, |_| None).unwrap().pools.is_empty());
        assert!(project(&trade, |k| creation.pools.get(k).cloned()).unwrap().events.transactions.is_empty());
        // The same factory lives on several chains. A registry keyed by both
        // chain and pool must never return a different chain's pool.
        for other in [1, 56, 8453].into_iter().filter(|id| *id != chain) {
            trade.number = 80_000_000;
            let out = project_on(other, &trade, |id, key| {
                assert_eq!(id, other);
                (id == creation.chain_id).then(|| creation.pools.get(key).cloned()).flatten()
            })
            .unwrap();
            assert!(out.events.transactions.is_empty());
        }
    }
}

#[test]
fn pancakeswap_v3_rejects_foreign_factories_and_malformed_creations() {
    let case = &pancake()[0];
    let chain = case["chain_id"].as_u64().unwrap();
    for mutate in [
        (|l: &mut Log| l.address[0] ^= 1) as fn(&mut Log),
        |l| l.topics[1][0] = 1, // noncanonical address
        |l| l.topics[3][0] = 1, // noncanonical fee
        |l| l.topics[3][28..].copy_from_slice(&1_000_000u32.to_be_bytes()),
        |l| l.data[..32].fill(0),
        |l| l.data[28..32].copy_from_slice(&16_384u32.to_be_bytes()),
        |l| l.data[32] = 1, // noncanonical pool
    ] {
        let mut block = receipt(&case["create"]);
        mutate(&mut logs(&mut block)[0]);
        assert!(project_on(chain, &block, |_, _| None).unwrap().pools.is_empty());
    }
}

#[test]
fn pancakeswap_v3_checks_all_seven_words_and_ignores_protocol_fees_in_amounts() {
    let case = &pancake()[0];
    let chain = case["chain_id"].as_u64().unwrap();
    let pools = project_on(chain, &receipt(&case["create"]), |_, _| None).unwrap().pools;
    let lookup = |_, k: &[u8]| pools.get(k).cloned();
    let trade = receipt(&case["swap"]);
    let expected = project_on(chain, &trade, lookup).unwrap().events;
    let mut changed = trade.clone();
    let data = &mut logs(&mut changed)[0].data;
    data[176..192].fill(0xff);
    data[208..224].fill(0xff);
    let actual = project_on(chain, &changed, lookup).unwrap().events;
    let original = &expected.transactions[0].logs[0];
    let updated = &actual.transactions[0].logs[0];
    assert_eq!(original.log, updated.log);
    assert_ne!(original.data, updated.data);
    for mutate in [
        (|l: &mut Log| l.data.truncate(160)) as fn(&mut Log),
        |l| l.data[64] = 1,  // price
        |l| l.data[96] = 1,  // liquidity
        |l| l.data[128] = 1, // signed tick
        |l| l.data[160] = 1, // first uint128 fee
        |l| l.data[192] = 1, // second uint128 fee
        |l| l.data[..32].fill(0),
        |l| l.data.copy_within(0..32, 32), // same sign
        |l| l.topics[1][0] = 1,
        |l| l.topics[2][0] = 1,
    ] {
        let mut malformed = trade.clone();
        mutate(&mut logs(&mut malformed)[0]);
        assert!(project_on(chain, &malformed, lookup).unwrap().events.transactions.is_empty());
    }
    let mut standard = capture("slipstream");
    logs(&mut standard)[0].address = original.address.clone();
    assert!(project_on(chain, &standard, lookup).unwrap().events.transactions.is_empty());
}

#[test]
fn unichain_twocrypto_uses_local_registration_and_preserves_both_december_trades() {
    let samples: Value = serde_json::from_str(include_str!("fixtures/unichain-curve.json")).unwrap();
    let mut init = receipt(&samples["twocrypto_created"]);
    let created = project(&init, |_| None).unwrap();
    let key = Hex::decode("3bfd9b2bc7f536cdc1179371af9d46abd1a457be").unwrap();
    let tokens = vec![Hex::decode(USDC).unwrap(), Hex::decode("2615a94df961278dcbc41fb0a54fec5f10a693ae").unwrap()];
    assert_eq!(created.pools.len(), 1);
    assert_eq!(created.pools[&key].tokens, tokens);
    let factory = &created.pools[&key].factory;
    assert_eq!(Hex::encode(factory), "c9fe0c63af9a39402e8a5514f9c43af0322b665f");
    for chain in [1, 56, 8453] {
        assert!(project_on(chain, &init, |_, _| None).unwrap().pools.is_empty());
    }
    init.number = 31_587_514;
    assert!(project(&init, |_| None).unwrap().pools.is_empty());
    init.number += 1;
    assert_eq!(project(&init, |_| None).unwrap().pools.len(), 1);
    logs(&mut init)[0].address[0] ^= 1;
    assert!(project(&init, |_| None).unwrap().pools.is_empty());
    for (name, index, input, output) in [
        ("twocrypto_swap_1", 21, "94935", "95314278059657688"),
        ("twocrypto_swap_2", 9, "27054", "26365567276295814"),
    ] {
        let mut trade = receipt(&samples[name]);
        assert!(project(&trade, |_| None).unwrap().events.transactions.is_empty());
        for chain in [1, 56, 8453] {
            assert!(project_on(chain, &trade, |_, k| created.pools.get(k).cloned())
                .unwrap()
                .events
                .transactions
                .is_empty());
        }
        let lookup = |k: &[u8]| created.pools.get(k).cloned();
        let events = project(&trade, lookup).unwrap().events;
        let [tx] = events.transactions.as_slice() else { panic!("one transaction") };
        let [log] = tx.logs.as_slice() else { panic!("one trade") };
        let Some(pb::log::Log::Swap(s)) = &log.log else { panic!("swap") };
        assert_eq!(tx.hash, trade.transaction_traces[0].hash);
        assert_eq!(log.block_index, index);
        assert_eq!(s.protocol.to_i32(), Venue::CurveCryptoNg as i32);
        assert_eq!(&s.factory, factory);
        assert_eq!(s.pool, key);
        assert_eq!(s.user, trade.transaction_traces[0].from);
        assert_eq!(s.input_token, tokens[0]);
        assert_eq!(s.input_amount, input);
        assert_eq!(s.output_token, tokens[1]);
        assert_eq!(s.output_amount, output);
        trade.number = 31_587_514;
        assert!(project(&trade, lookup).unwrap().events.transactions.is_empty());
    }
}
