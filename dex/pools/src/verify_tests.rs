//! Synthetic-block tests of `project_verified`: each rule keeps the real
//! creation and drops the forged one, and with everything verified the output
//! equals `project`'s.

use super::*;
use crate::test_support::*;
use crate::tests::balancer_pool_registered;
use substreams_ethereum::pb::eth::v2::{Call, TransactionTraceStatus};
use tiny_keccak::{Hasher, Keccak};

const FACTORY: u8 = 0xfa;
const DEPLOYER: u8 = 0xde;
const ATTACKER: u8 = 0xa7;
const POOL_MANAGER: u8 = 0x44;
const VAULT: u8 = 0xba;
const POOL: u8 = 0x50;
const TOKEN0: u8 = 0x10;
const TOKEN1: u8 = 0x11;
const TOKEN2: u8 = 0x12;

fn a20(byte: u8) -> [u8; 20] {
    [byte; 20]
}

fn verification() -> Verification {
    Verification {
        uniswap_v4_pool_managers: [a20(POOL_MANAGER)].into(),
        balancer_v3_vaults: [a20(VAULT)].into(),
        deployers: [(a20(FACTORY), a20(DEPLOYER))].into(),
    }
}

fn verified(input: &Block) -> Verified {
    project_verified(input, &verification()).unwrap()
}

fn pair_created(emitter: u8, token0: u8, token1: u8) -> Log {
    log(
        &addr(emitter),
        vec![topic0("PairCreated(address,address,address,uint256)"), word(&addr(token0)), word(&addr(token1))],
        concat(&[word(&addr(POOL)), uint(1)]),
    )
}

fn v3_pool_created(emitter: u8) -> Log {
    log(
        &addr(emitter),
        vec![
            topic0("PoolCreated(address,address,uint24,int24,address)"),
            word(&addr(TOKEN0)),
            word(&addr(TOKEN1)),
            uint(3000),
        ],
        concat(&[uint(60), word(&addr(POOL))]),
    )
}

/// A CREATE (or CREATE2) call: `caller` created `address`.
fn create(index: u32, parent_index: u32, depth: u32, caller: &[u8], address: &[u8]) -> Call {
    Call {
        index,
        parent_index,
        depth,
        call_type: CallType::Create.into(),
        caller: caller.to_vec(),
        address: address.to_vec(),
        ..Default::default()
    }
}

/// A transaction whose root call emitted `logs` and that also made `calls`.
fn trx_with(logs: Vec<Log>, calls: Vec<Call>) -> TransactionTrace {
    let mut trx = trx(&addr(0xee), logs);
    trx.calls.extend(calls);
    trx
}

fn keccak(data: &[u8]) -> Vec<u8> {
    let mut hasher = Keccak::v256();
    hasher.update(data);
    let mut out = [0u8; 32];
    hasher.finalize(&mut out);
    out.to_vec()
}

/// A Uniswap V4 `Initialize` with `id`, or with the key's own id when `None`.
/// The expected id hashes the raw ABI words of the log (topics 2 and 3, then
/// fee, tickSpacing and hooks), independently of `pool_id`'s re-encoding.
fn initialize(emitter: u8, tick_spacing: Vec<u8>, id: Option<Vec<u8>>) -> Log {
    let (currency0, currency1, fee, hooks) = (word(&addr(TOKEN0)), word(&addr(TOKEN1)), uint(500), word(&addr(0x0c)));
    let id = id.unwrap_or_else(|| {
        keccak(&concat(&[
            currency0.clone(),
            currency1.clone(),
            fee.clone(),
            tick_spacing.clone(),
            hooks.clone(),
        ]))
    });
    log(
        &addr(emitter),
        vec![
            topic0("Initialize(bytes32,address,address,uint24,int24,address,uint160,int24)"),
            id,
            currency0,
            currency1,
        ],
        concat(&[fee, tick_spacing, hooks, uint(1 << 96), uint(0)]),
    )
}

fn assert_pools(pools: &Pools, expected: &[(&[u8], Pool)]) {
    let actual: Vec<_> = pools
        .pools
        .iter()
        .map(|created| (created.address.clone(), created.pool.as_option().cloned().unwrap()))
        .collect();
    let expected: Vec<_> = expected.iter().map(|(address, pool)| (Hex::encode(address), pool.clone())).collect();
    assert_eq!(actual, expected);
}

fn pool(tokens: &[u8], factory: u8) -> Pool {
    Pool {
        tokens: tokens.iter().map(|token| addr(*token)).collect(),
        factory: addr(factory),
    }
}

#[test]
fn a_pool_its_factory_created_is_kept() {
    for log in [pair_created(FACTORY, TOKEN0, TOKEN1), v3_pool_created(FACTORY)] {
        let input = block(vec![trx_with(vec![log], vec![create(2, 1, 1, &addr(FACTORY), &addr(POOL))])]);
        let result = verified(&input);
        assert_pools(&result.pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);
        assert_eq!(result.dropped, Dropped::default());
    }
}

#[test]
fn a_forged_creation_before_the_real_one_is_dropped_and_the_real_one_wins() {
    // The attacker's call emits a PairCreated for the pool, with other tokens,
    // then calls the real factory, which creates the pool and logs its own.
    let input = block(vec![trx_with(
        vec![pair_created(ATTACKER, TOKEN2, TOKEN2), pair_created(FACTORY, TOKEN0, TOKEN1)],
        vec![create(3, 2, 2, &addr(FACTORY), &addr(POOL))],
    )]);
    let unverified = project(&input).unwrap();
    assert_eq!(
        unverified.pools[0].pool.tokens,
        vec![addr(TOKEN2), addr(TOKEN2)],
        "project keeps the forged entry"
    );

    let result = verified(&input);
    assert_pools(&result.pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);
    assert_eq!(
        result.dropped,
        Dropped {
            not_created_by_emitter: 1,
            ..Default::default()
        }
    );
}

#[test]
fn a_creation_without_its_create_call_is_dropped() {
    // No CREATE at all: a pool that does not exist yet.
    let input = block(vec![trx(&addr(ATTACKER), vec![pair_created(ATTACKER, TOKEN0, TOKEN1)])]);
    let result = verified(&input);
    assert!(result.pools.pools.is_empty());
    assert_eq!(result.dropped.not_created_by_emitter, 1);
}

#[test]
fn a_creation_by_a_reverted_or_failed_create_call_is_dropped() {
    for (state_reverted, status_failed) in [(true, false), (false, true)] {
        let mut creation = create(2, 1, 1, &addr(FACTORY), &addr(POOL));
        creation.state_reverted = state_reverted;
        creation.status_failed = status_failed;
        let input = block(vec![trx_with(vec![pair_created(FACTORY, TOKEN0, TOKEN1)], vec![creation])]);
        let result = verified(&input);
        assert!(result.pools.pools.is_empty());
        assert_eq!(result.dropped.not_created_by_emitter, 1);
    }
}

#[test]
fn a_pool_created_by_a_configured_deployer_is_kept_and_by_another_contract_dropped() {
    // PancakeSwap V3: the factory logs PoolCreated, its deployer runs CREATE2.
    let by_deployer = block(vec![trx_with(
        vec![v3_pool_created(FACTORY)],
        vec![create(3, 2, 2, &addr(DEPLOYER), &addr(POOL))],
    )]);
    assert_pools(&verified(&by_deployer).pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);

    // The deployer is configured for FACTORY only.
    let other_emitter = block(vec![trx_with(
        vec![v3_pool_created(ATTACKER)],
        vec![create(3, 2, 2, &addr(DEPLOYER), &addr(POOL))],
    )]);
    assert_eq!(verified(&other_emitter).dropped.not_created_by_emitter, 1);

    let unconfigured = block(vec![trx_with(vec![v3_pool_created(FACTORY)], vec![create(3, 2, 2, &addr(0xd0), &addr(POOL))])]);
    assert_eq!(verified(&unconfigured).dropped.not_created_by_emitter, 1);
}

#[test]
fn a_contract_pool_in_a_transaction_without_call_traces_is_dropped() {
    let mut receipt_only = trx(
        &addr(0xee),
        vec![pair_created(FACTORY, TOKEN0, TOKEN1), initialize(POOL_MANAGER, uint(60), None)],
    );
    receipt_only.calls.clear();
    let result = verified(&block(vec![receipt_only]));
    // The V4 pool needs no trace; the pair does.
    assert_eq!(result.pools.pools.len(), 1);
    assert_eq!(result.pools.pools[0].address.len(), 64);
    assert_eq!(
        result.dropped,
        Dropped {
            no_call_traces: 1,
            ..Default::default()
        }
    );
}

#[test]
fn uniswap_v4_needs_a_configured_pool_manager_and_a_matching_id() {
    let id = |log: &Log| log.topics[1].clone();

    let real = initialize(POOL_MANAGER, uint(60), None);
    let result = verified(&block(vec![trx(&addr(0xee), vec![real.clone()])]));
    assert_pools(
        &result.pools,
        &[(
            &id(&real),
            Pool {
                tokens: vec![addr(TOKEN0), addr(TOKEN1)],
                factory: addr(POOL_MANAGER),
            },
        )],
    );
    assert_eq!(result.dropped, Dropped::default());

    // A negative tickSpacing is sign-extended in the key.
    let negative = initialize(POOL_MANAGER, vec![0xff; 32], None);
    assert_eq!(verified(&block(vec![trx(&addr(0xee), vec![negative])])).pools.pools.len(), 1);

    let foreign = initialize(ATTACKER, uint(60), None);
    let result = verified(&block(vec![trx(&addr(0xee), vec![foreign])]));
    assert!(result.pools.pools.is_empty());
    assert_eq!(result.dropped.foreign_pool_manager, 1);

    let mismatched = initialize(POOL_MANAGER, uint(60), Some(vec![0x77; 32]));
    let result = verified(&block(vec![trx(&addr(0xee), vec![mismatched])]));
    assert!(result.pools.pools.is_empty());
    assert_eq!(result.dropped.pool_id_mismatch, 1);

    // A fee or tickSpacing word out of its type's range has no key.
    for (fee_word, tick_spacing) in [(uint(1 << 24), uint(60)), (uint(500), uint(1 << 23))] {
        let mut out_of_range = initialize(POOL_MANAGER, tick_spacing, None);
        out_of_range.data[..32].copy_from_slice(&fee_word);
        let result = verified(&block(vec![trx(&addr(0xee), vec![out_of_range])]));
        assert_eq!(result.dropped.pool_id_mismatch, 1);
    }
}

#[test]
fn balancer_v3_needs_a_configured_vault() {
    let tokens = [addr(TOKEN0), addr(TOKEN1)];
    let real = verified(&block(vec![trx(&addr(0xee), vec![balancer_pool_registered(&addr(VAULT), &tokens)])]));
    assert_pools(&real.pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);

    let foreign = verified(&block(vec![trx(&addr(0xee), vec![balancer_pool_registered(&addr(ATTACKER), &tokens)])]));
    assert!(foreign.pools.pools.is_empty());
    assert_eq!(
        foreign.dropped,
        Dropped {
            foreign_vault: 1,
            ..Default::default()
        }
    );
}

#[test]
fn bancor_features_addition_never_verifies() {
    // ContractFeatures logs the address that enabled features; it never
    // creates that contract.
    let features = log(&addr(FACTORY), vec![topic0("FeaturesAddition(address,uint256)"), word(&addr(POOL))], uint(1));
    let input = block(vec![trx_with(vec![features], vec![create(2, 1, 1, &addr(0xcc), &addr(POOL))])]);
    assert_eq!(verified(&input).dropped.not_created_by_emitter, 1);

    // The legacy BancorConverterFactory creates the converter itself.
    let new_converter = log(
        &addr(FACTORY),
        vec![topic0("NewConverter(address,address)"), word(&addr(POOL)), word(&addr(0x0e))],
        vec![],
    );
    let input = block(vec![trx_with(vec![new_converter], vec![create(2, 1, 1, &addr(FACTORY), &addr(POOL))])]);
    assert_eq!(verified(&input).pools.pools.len(), 1);
}

/// A Curve factory transaction: the factory CREATEs `created`, and logs
/// `PlainPoolDeployed`.
fn curve_plain_pool(created: u8, creator: u8) -> TransactionTrace {
    let deployed = log(
        &addr(FACTORY),
        vec![topic0("PlainPoolDeployed(address[],uint256,uint256,address)")],
        concat(&[
            uint(128),
            uint(100),
            uint(4_000_000),
            word(&addr(0x0d)),
            uint(2),
            word(&addr(TOKEN0)),
            word(&addr(TOKEN1)),
        ]),
    );
    trx_with(vec![deployed], vec![create(2, 1, 1, &addr(creator), &addr(created))])
}

#[test]
fn curve_factory_pools_need_the_factory_to_create_them() {
    assert_eq!(verified(&block(vec![curve_plain_pool(POOL, FACTORY)])).pools.pools.len(), 1);
    assert_eq!(verified(&block(vec![curve_plain_pool(POOL, 0xcc)])).dropped.not_created_by_emitter, 1);
}

/// A Curve direct StableSwap deployment of `POOL` with three coins.
fn curve_direct_deployment() -> TransactionTrace {
    let constructor = concat(&[
        word(&addr(0x0e)),
        word(&addr(TOKEN0)),
        word(&addr(TOKEN1)),
        word(&addr(TOKEN2)),
        word(&addr(0x1b)),
        uint(200),
        uint(4_000_000),
        uint(0),
    ]);
    let mut deploy = trx(&[], vec![]);
    deploy.input = [vec![0x60, 0x80, 0x60, 0x40], constructor].concat();
    deploy.calls[0].call_type = CallType::Create.into();
    deploy.calls[0].address = addr(0x52);
    deploy
}

#[test]
fn everything_verified_equals_project_in_order_and_first_writer() {
    let mut second_writer = pair_created(0xfb, TOKEN2, TOKEN2);
    second_writer.data[..32].copy_from_slice(&word(&addr(POOL)));
    let mut failed = trx_with(vec![v3_pool_created(FACTORY)], vec![]);
    failed.status = TransactionTraceStatus::Reverted.into();
    let input = block(vec![
        failed,
        trx_with(
            vec![
                pair_created(FACTORY, TOKEN0, TOKEN1),
                initialize(POOL_MANAGER, uint(10), None),
                balancer_pool_registered(&addr(VAULT), &[addr(TOKEN2)]),
            ],
            vec![create(2, 1, 1, &addr(FACTORY), &addr(POOL))],
        ),
        curve_plain_pool(0x51, FACTORY),
        curve_direct_deployment(),
        // A later creation of the same pool, created by its own emitter: the
        // first writer still wins.
        trx_with(vec![second_writer], vec![create(2, 1, 1, &addr(0xfb), &addr(POOL))]),
    ]);

    let result = verified(&input);
    assert_eq!(result.dropped, Dropped::default());
    assert_eq!(result.pools, project(&input).unwrap());
    assert_eq!(result.pools.pools.len(), 4, "the Balancer, V2 and later pairs share an address");
    assert_eq!(result.pools.pools[0].pool.tokens, vec![addr(TOKEN0), addr(TOKEN1)]);
}

#[test]
fn a_missing_receipt_fails_the_block_as_project_does() {
    let mut receipt_only = trx(&addr(0xee), vec![pair_created(FACTORY, TOKEN0, TOKEN1)]);
    receipt_only.calls.clear();
    receipt_only.receipt = buffa::MessageField::none();
    let input = block(vec![receipt_only]);
    assert!(project(&input).is_err());
    assert!(project_verified(&input, &verification()).is_err());
}

#[test]
fn an_empty_verification_keeps_only_contract_pools() {
    let input = block(vec![trx_with(
        vec![
            pair_created(FACTORY, TOKEN0, TOKEN1),
            initialize(POOL_MANAGER, uint(60), None),
            balancer_pool_registered(&addr(VAULT), &[addr(TOKEN2)]),
        ],
        vec![create(2, 1, 1, &addr(FACTORY), &addr(POOL))],
    )]);
    let result = project_verified(&input, &Verification::default()).unwrap();
    assert_eq!(result.pools.pools.len(), 1);
    assert_eq!(
        result.dropped,
        Dropped {
            foreign_pool_manager: 1,
            foreign_vault: 1,
            ..Default::default()
        }
    );
    assert_eq!(result.dropped.total(), 2);
}
