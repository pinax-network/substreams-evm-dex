//! The parameters, and the entries' encoding over synthetic blocks; the
//! verification rules themselves are tested in `dex-pools`.

use super::*;
use common::testing::*;
use dex_pools::eth::{Call, CallType, Log, TransactionTrace};
use substreams::buffa::Message;

const FACTORY: u8 = 0xfa;
const POOL: u8 = 0x50;
const TOKEN0: u8 = 0x10;
const TOKEN1: u8 = 0x11;

fn hex20(byte: u8) -> String {
    format!("0x{}", Hex::encode(addr(byte)))
}

fn decode_pool(entry: &Entry) -> Pool {
    let value = entry.value.as_option().unwrap();
    assert_eq!(value.type_url, POOL_TYPE_URL);
    Pool::decode(&mut value.value.as_ref()).unwrap()
}

fn pair_created(emitter: u8) -> Log {
    log(
        &addr(emitter),
        vec![topic0("PairCreated(address,address,address,uint256)"), word(&addr(TOKEN0)), word(&addr(TOKEN1))],
        [word(&addr(POOL)), uint(1)].concat(),
    )
}

/// A transaction calling FACTORY, which CREATEs POOL and logs PairCreated.
fn factory_creates_pool(emitter: u8) -> TransactionTrace {
    let mut trx = trx(&addr(FACTORY), vec![pair_created(emitter)]);
    trx.calls.push(Call {
        index: 2,
        parent_index: 1,
        depth: 1,
        call_type: CallType::Create.into(),
        caller: addr(FACTORY),
        address: addr(POOL),
        ..Default::default()
    });
    trx
}

#[test]
fn the_manifest_params_are_ethereums() {
    let manifest = include_str!("../substreams.yaml");
    let line = manifest
        .lines()
        .find_map(|line| line.trim().strip_prefix("map_pool_entries: "))
        .expect("the manifest sets map_pool_entries's params");
    assert_eq!(line, format!("\"{ETHEREUM_PARAMS}\""));

    let verification = parse_params(ETHEREUM_PARAMS).unwrap();
    let a = |hex: &str| <[u8; 20]>::try_from(Hex::decode(hex).unwrap().as_slice()).unwrap();
    assert_eq!(verification.uniswap_v4_pool_managers, [a("000000000004444c5dc75cb358380d2e3de08a90")].into());
    assert_eq!(verification.balancer_v3_vaults, [a("ba1333333333a1ba1108e8412f11850a5c319ba9")].into());
    assert_eq!(
        verification.deployers,
        [(a("0bfbcf9fa4f9c56b0f40a671ad40e0805a091865"), a("41ff9aa7e16b8b1a8a8dc4f0efacd93d02d071c9"))].into()
    );
}

#[test]
fn params_accept_any_key_order_and_empty_lists() {
    let params = format!("deployers=&balancer_v3_vaults=&uniswap_v4_pool_managers={},{}", hex20(1), hex20(2));
    let verification = parse_params(&params).unwrap();
    assert_eq!(verification.uniswap_v4_pool_managers.len(), 2);
    assert!(verification.balancer_v3_vaults.is_empty());
    assert!(verification.deployers.is_empty());
}

#[test]
fn params_are_strict() {
    let good = hex20(1);
    let upper = format!("0x{}", "AB".repeat(20));
    let cases = [
        String::new(),
        format!("uniswap_v4_pool_managers={good}&balancer_v3_vaults="),
        format!("uniswap_v4_pool_managers={good}&balancer_v3_vaults=&deployers=&extra=1"),
        format!("uniswap_v4_pool_managers={good}&uniswap_v4_pool_managers={good}&balancer_v3_vaults=&deployers="),
        format!("uniswap_v4_pool_managers={good},{good}&balancer_v3_vaults=&deployers="),
        format!("uniswap_v4_pool_managers={upper}&balancer_v3_vaults=&deployers="),
        format!("uniswap_v4_pool_managers={}&balancer_v3_vaults=&deployers=", &good[2..]),
        format!("uniswap_v4_pool_managers={}&balancer_v3_vaults=&deployers=", &good[..41]),
        format!("uniswap_v4_pool_managers= {good}&balancer_v3_vaults=&deployers="),
        format!("uniswap_v4_pool_managers={good},&balancer_v3_vaults=&deployers="),
        format!("uniswap_v4_pool_managers=&balancer_v3_vaults=&deployers={good}"),
        format!("uniswap_v4_pool_managers=&balancer_v3_vaults=&deployers={good}:{good}:{good}"),
        "uniswap_v4_pool_managers&balancer_v3_vaults=&deployers=".to_string(),
    ];
    for params in cases {
        assert!(parse_params(&params).is_err(), "{params:?} should be rejected");
    }
}

#[test]
fn entries_carry_the_raw_key_and_the_packed_pool() {
    let verification = parse_params(ETHEREUM_PARAMS).unwrap();
    let (entries, dropped) = project(&block(vec![factory_creates_pool(FACTORY)]), &verification).unwrap();
    assert_eq!(dropped, Dropped::default());
    assert!(entries.if_not_exist);
    assert_eq!(entries.entries.len(), 1);
    assert_eq!(entries.entries[0].key.as_option().unwrap().bytes, addr(POOL));
    let pool = decode_pool(&entries.entries[0]);
    assert_eq!(pool.tokens, vec![addr(TOKEN0), addr(TOKEN1)]);
    assert_eq!(pool.factory, addr(FACTORY));
}

#[test]
fn an_unverified_creation_is_counted_and_not_written() {
    // The pool is created by FACTORY, but the event comes from another contract.
    let verification = parse_params(ETHEREUM_PARAMS).unwrap();
    let (entries, dropped) = project(&block(vec![factory_creates_pool(0xa7)]), &verification).unwrap();
    assert_eq!(entries, SinkEntries::default());
    assert_eq!(dropped.not_created_by_emitter, 1);
}

#[test]
fn a_block_without_pool_creations_gives_the_empty_default() {
    let verification = parse_params(ETHEREUM_PARAMS).unwrap();
    let (entries, dropped) = project(&block(vec![trx(&addr(0xee), vec![])]), &verification).unwrap();
    assert_eq!(entries, SinkEntries::default());
    assert_eq!(dropped, Dropped::default());
}
