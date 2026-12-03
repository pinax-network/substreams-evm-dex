//! Synthetic-block tests of `project_verified`: each rule keeps the real
//! creation and drops the forged one, and with everything verified the output
//! equals `project`'s. No captured block or live run backs them yet.

use super::*;
use crate::test_support::*;
use crate::tests::balancer_pool_registered;
use substreams_ethereum::pb::eth::v2::{Call, TransactionReceipt, TransactionTraceStatus};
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

fn pair_created_for(emitter: u8, token0: u8, token1: u8, pool: u8) -> Log {
    log(
        &addr(emitter),
        vec![topic0("PairCreated(address,address,address,uint256)"), word(&addr(token0)), word(&addr(token1))],
        concat(&[word(&addr(pool)), uint(1)]),
    )
}

fn pair_created(emitter: u8, token0: u8, token1: u8) -> Log {
    pair_created_for(emitter, token0, token1, POOL)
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

/// A call: `caller` called (or, for `Create`, created) `address`.
fn call(index: u32, parent_index: u32, call_type: CallType, caller: u8, address: u8, logs: Vec<Log>) -> Call {
    Call {
        index,
        parent_index,
        depth: if parent_index == 0 { 0 } else { 1 },
        call_type: call_type.into(),
        caller: addr(caller),
        address: addr(address),
        logs,
        ..Default::default()
    }
}

/// A CREATE (or CREATE2) call: `caller` created `address`.
fn create(index: u32, parent_index: u32, caller: u8, address: u8) -> Call {
    call(index, parent_index, CallType::Create, caller, address, vec![])
}

/// `log` at block-wide `ordinal`, which orders a transaction's logs.
fn at(mut log: Log, ordinal: u64) -> Log {
    log.ordinal = ordinal;
    log
}

/// A successful transaction made of `calls`; the receipt carries their logs.
fn tx(calls: Vec<Call>) -> TransactionTrace {
    let mut logs: Vec<Log> = calls.iter().flat_map(|call| call.logs.clone()).collect();
    logs.sort_by_key(|log| log.ordinal);
    TransactionTrace {
        status: TransactionTraceStatus::Succeeded.into(),
        from: addr(0xf0),
        to: calls.first().map(|call| call.address.clone()).unwrap_or_default(),
        hash: vec![0xaa; 32],
        calls,
        receipt: TransactionReceipt { logs, ..Default::default() }.into(),
        ..Default::default()
    }
}

/// The emitter's root call logs `log` and CREATEs `pool` itself.
fn factory_creates(emitter: u8, log: Log, pool: u8) -> TransactionTrace {
    tx(vec![call(1, 0, CallType::Call, 0xf0, emitter, vec![at(log, 10)]), create(2, 1, emitter, pool)])
}

fn keccak(data: &[u8]) -> Vec<u8> {
    let mut hasher = Keccak::v256();
    hasher.update(data);
    let mut out = [0u8; 32];
    hasher.finalize(&mut out);
    out.to_vec()
}

/// A Uniswap V4 `Initialize` with `fee` and `tick_spacing` words and `id`, or
/// the key's own id when `None`. The expected id hashes the raw ABI words of
/// the log (topics 2 and 3, then fee, tickSpacing and hooks), independently of
/// `pool_id`'s re-encoding.
fn initialize_with(emitter: u8, fee: Vec<u8>, tick_spacing: Vec<u8>, id: Option<Vec<u8>>) -> Log {
    let (currency0, currency1, hooks) = (word(&addr(TOKEN0)), word(&addr(TOKEN1)), word(&addr(0x0c)));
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

fn initialize(emitter: u8, tick_spacing: Vec<u8>, id: Option<Vec<u8>>) -> Log {
    initialize_with(emitter, uint(500), tick_spacing, id)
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

fn only(dropped: Dropped) -> impl Fn(&Verified) {
    move |result| assert_eq!(result.dropped, dropped)
}

#[test]
fn a_pool_its_factory_created_is_kept() {
    for log in [pair_created(FACTORY, TOKEN0, TOKEN1), v3_pool_created(FACTORY)] {
        let result = verified(&block(vec![factory_creates(FACTORY, log, POOL)]));
        assert_pools(&result.pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);
        only(Dropped::default())(&result);
    }
}

#[test]
fn a_forged_creation_before_the_real_one_is_dropped_and_the_real_one_wins() {
    // The attacker's call logs a PairCreated for the pool, with other tokens,
    // then calls the real factory, which creates the pool and logs its own.
    let input = block(vec![tx(vec![
        call(1, 0, CallType::Call, 0xf0, ATTACKER, vec![at(pair_created(ATTACKER, TOKEN2, TOKEN2), 10)]),
        call(2, 1, CallType::Call, ATTACKER, FACTORY, vec![at(pair_created(FACTORY, TOKEN0, TOKEN1), 20)]),
        create(3, 2, FACTORY, POOL),
    ])]);
    let unverified = project(&input).unwrap();
    assert_eq!(
        unverified.pools[0].pool.tokens,
        vec![addr(TOKEN2), addr(TOKEN2)],
        "project keeps the forged entry"
    );

    let result = verified(&input);
    assert_pools(&result.pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);
    only(Dropped {
        not_created_by_emitter: 1,
        ..Default::default()
    })(&result);
}

#[test]
fn a_creation_without_its_create_call_is_dropped() {
    // No CREATE at all: a pool that does not exist yet.
    let input = block(vec![tx(vec![call(
        1,
        0,
        CallType::Call,
        0xf0,
        ATTACKER,
        vec![at(pair_created(ATTACKER, TOKEN0, TOKEN1), 10)],
    )])]);
    let result = verified(&input);
    assert!(result.pools.pools.is_empty());
    assert_eq!(result.dropped.not_created_by_emitter, 1);
}

#[test]
fn the_create_must_make_the_events_pool() {
    // The factory created a contract, but not the pool its event names.
    let result = verified(&block(vec![factory_creates(FACTORY, pair_created(FACTORY, TOKEN0, TOKEN1), 0x51)]));
    assert!(result.pools.pools.is_empty());
    assert_eq!(result.dropped.not_created_by_emitter, 1);
}

#[test]
fn the_create_must_be_a_child_of_the_emitting_call() {
    // The factory logs the pair in one call and creates it in another.
    let input = block(vec![tx(vec![
        call(1, 0, CallType::Call, 0xf0, ATTACKER, vec![]),
        call(2, 1, CallType::Call, ATTACKER, FACTORY, vec![at(pair_created(FACTORY, TOKEN0, TOKEN1), 10)]),
        call(3, 1, CallType::Call, ATTACKER, FACTORY, vec![]),
        create(4, 3, FACTORY, POOL),
    ])]);
    assert_eq!(verified(&input).dropped.not_created_by_emitter, 1);
}

#[test]
fn a_creation_by_a_reverted_or_failed_create_call_is_dropped() {
    for (state_reverted, status_failed) in [(true, false), (false, true)] {
        let mut trx = factory_creates(FACTORY, pair_created(FACTORY, TOKEN0, TOKEN1), POOL);
        trx.calls[1].state_reverted = state_reverted;
        trx.calls[1].status_failed = status_failed;
        let result = verified(&block(vec![trx]));
        assert!(result.pools.pools.is_empty());
        assert_eq!(result.dropped.not_created_by_emitter, 1);
    }
}

/// PancakeSwap V3's shape: the factory's call logs PoolCreated and calls its
/// deployer, which runs CREATE2.
fn through_deployer(emitter: u8, deployer: u8, deployer_parent: u32) -> TransactionTrace {
    tx(vec![
        call(1, 0, CallType::Call, 0xf0, ATTACKER, vec![]),
        call(2, 1, CallType::Call, ATTACKER, emitter, vec![at(v3_pool_created(emitter), 10)]),
        call(3, deployer_parent, CallType::Call, emitter, deployer, vec![]),
        create(4, 3, deployer, POOL),
    ])
}

#[test]
fn a_pool_created_by_a_configured_deployer_is_kept() {
    let result = verified(&block(vec![through_deployer(FACTORY, DEPLOYER, 2)]));
    assert_pools(&result.pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);

    // The deployer is configured for FACTORY only.
    assert_eq!(
        verified(&block(vec![through_deployer(ATTACKER, DEPLOYER, 2)])).dropped.not_created_by_emitter,
        1
    );
    // An unconfigured deployer.
    assert_eq!(verified(&block(vec![through_deployer(FACTORY, 0xd0, 2)])).dropped.not_created_by_emitter, 1);
    // The deployer call does not come from the emitting call.
    assert_eq!(verified(&block(vec![through_deployer(FACTORY, DEPLOYER, 1)])).dropped.not_created_by_emitter, 1);
}

#[test]
fn a_contract_pool_in_a_transaction_without_call_traces_is_dropped() {
    let mut receipt_only = factory_creates(FACTORY, pair_created(FACTORY, TOKEN0, TOKEN1), POOL);
    receipt_only
        .receipt
        .as_option_mut()
        .unwrap()
        .logs
        .push(at(initialize(POOL_MANAGER, uint(60), None), 20));
    receipt_only.calls.clear();
    let result = verified(&block(vec![receipt_only]));
    // The V4 pool needs no trace; the pair does.
    assert_eq!(result.pools.pools.len(), 1);
    assert_eq!(result.pools.pools[0].address.len(), 64);
    only(Dropped {
        no_call_traces: 1,
        ..Default::default()
    })(&result);
}

#[test]
fn uniswap_v4_needs_a_configured_pool_manager_and_a_matching_id() {
    let kept = |log: Log| verified(&block(vec![trx(&addr(0xee), vec![log])]));

    let real = initialize(POOL_MANAGER, uint(60), None);
    let result = kept(real.clone());
    assert_pools(
        &result.pools,
        &[(
            &real.topics[1],
            Pool {
                tokens: vec![addr(TOKEN0), addr(TOKEN1)],
                factory: addr(POOL_MANAGER),
            },
        )],
    );
    only(Dropped::default())(&result);

    // A negative tickSpacing is sign-extended in the key.
    assert_eq!(kept(initialize(POOL_MANAGER, vec![0xff; 32], None)).pools.pools.len(), 1);
    // A three-byte fee: the dynamic-fee flag 0x800000, and the largest static fee.
    for fee in [0x80_0000, 1_000_000] {
        assert_eq!(
            kept(initialize_with(POOL_MANAGER, uint(fee), uint(60), None)).pools.pools.len(),
            1,
            "fee {fee:#x}"
        );
    }

    let result = kept(initialize(ATTACKER, uint(60), None));
    assert!(result.pools.pools.is_empty());
    assert_eq!(result.dropped.foreign_pool_manager, 1);

    let result = kept(initialize(POOL_MANAGER, uint(60), Some(vec![0x77; 32])));
    assert!(result.pools.pools.is_empty());
    assert_eq!(result.dropped.pool_id_mismatch, 1);

    // A fee or tickSpacing word out of its type's range has no key.
    for (fee, tick_spacing) in [(uint(1 << 24), uint(60)), (uint(500), uint(1 << 23))] {
        assert_eq!(kept(initialize_with(POOL_MANAGER, fee, tick_spacing, None)).dropped.pool_id_mismatch, 1);
    }
}

#[test]
fn balancer_v3_needs_a_configured_vault() {
    let tokens = [addr(TOKEN0), addr(TOKEN1)];
    let real = verified(&block(vec![trx(&addr(0xee), vec![balancer_pool_registered(&addr(VAULT), &tokens)])]));
    assert_pools(&real.pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);

    let foreign = verified(&block(vec![trx(&addr(0xee), vec![balancer_pool_registered(&addr(ATTACKER), &tokens)])]));
    assert!(foreign.pools.pools.is_empty());
    only(Dropped {
        foreign_vault: 1,
        ..Default::default()
    })(&foreign);
}

#[test]
fn bancor_features_addition_never_verifies() {
    // ContractFeatures logs the address that enabled features; it never
    // creates that contract.
    let features = log(&addr(FACTORY), vec![topic0("FeaturesAddition(address,uint256)"), word(&addr(POOL))], uint(1));
    let mut trx = factory_creates(FACTORY, features, POOL);
    trx.calls[1].caller = addr(0xcc);
    assert_eq!(verified(&block(vec![trx])).dropped.not_created_by_emitter, 1);

    // The legacy BancorConverterFactory creates the converter itself.
    let new_converter = log(
        &addr(FACTORY),
        vec![topic0("NewConverter(address,address)"), word(&addr(POOL)), word(&addr(0x0e))],
        vec![],
    );
    assert_eq!(verified(&block(vec![factory_creates(FACTORY, new_converter, POOL)])).pools.pools.len(), 1);
}

// ── Curve ────────────────────────────────────────────────────────────────────

/// A deployment transaction: its root CREATE makes `created` from `input`.
fn deployment(input: Vec<u8>, created: u8) -> TransactionTrace {
    let mut deploy = trx(&[], vec![]);
    deploy.input = input;
    deploy.calls[0].call_type = CallType::Create.into();
    deploy.calls[0].address = addr(created);
    deploy
}

/// 3pool's constructor: owner, coins[3], pool_token, A, fee, admin_fee.
fn three_pool_deployment(created: u8) -> TransactionTrace {
    let constructor = concat(&[
        word(&addr(0x0e)),
        word(&addr(TOKEN0)),
        word(&addr(TOKEN1)),
        word(&addr(TOKEN2)),
        word(&addr(0x1b)),
        uint(200),
        uint(4_000_000),
        uint(5_000_000_000),
    ]);
    deployment([vec![0x61; 64], constructor].concat(), created)
}

#[test]
fn curve_constructor_entries_are_never_verified() {
    // 300 bytes of init code that is not a Curve pool.
    let not_curve: Vec<u8> = (0..300u32).map(|i| (i * 37 + 11) as u8).collect();
    // A 2-coin pool's constructor (owner, coins[2], pool_token, A, fee,
    // admin_fee): the 3-coin parse takes the owner as coin 0.
    let (owner, eth, steth) = (addr(0x0e), vec![0xee; 20], addr(0x57));
    let two_coins = [
        vec![0x61u8; 64],
        concat(&[
            word(&owner),
            word(&eth),
            word(&steth),
            word(&addr(0x1b)),
            uint(50),
            uint(4_000_000),
            uint(5_000_000_000),
        ]),
    ]
    .concat();
    // A metapool's constructor (owner, coins[2], pool_token, base_pool, A,
    // fee, admin_fee) has 3pool's types: the LP token becomes coin 2.
    let metapool = [
        vec![0x61u8; 64],
        concat(&[
            word(&addr(0x0e)),
            word(&addr(TOKEN0)),
            word(&addr(TOKEN1)),
            word(&addr(0x1b)),
            word(&addr(0xb5)),
            uint(100),
            uint(4_000_000),
            uint(5_000_000_000),
        ]),
    ]
    .concat();
    for (input, misread) in [
        (not_curve, None),
        (two_coins, Some(vec![owner, eth, steth])),
        (metapool, Some(vec![addr(TOKEN0), addr(TOKEN1), addr(0x1b)])),
    ] {
        let input = block(vec![deployment(input, 0x52)]);
        let unverified = project(&input).unwrap().pools;
        assert_eq!(unverified.len(), 1, "project keeps the entry");
        if let Some(tokens) = misread {
            assert_eq!(unverified[0].pool.tokens, tokens, "project misreads the coins");
        }
        let result = verified(&input);
        assert!(result.pools.pools.is_empty());
        only(Dropped {
            curve_constructor: 1,
            ..Default::default()
        })(&result);
    }
    // 3pool itself, whose layout the parser targets, is dropped too.
    assert_eq!(verified(&block(vec![three_pool_deployment(0x52)])).dropped.curve_constructor, 1);
}

#[test]
fn project_writes_a_deployments_constructor_entry_before_its_logs_and_verified_drops_it() {
    // A wallet deploys a Balancer V3 pool whose constructor registers it with
    // the Vault, and whose constructor tail happens to read as a Curve pool.
    // `project` writes the constructor entry first (v0.8.0's order), which
    // hides the registration; `project_verified` drops it, so the Vault's
    // entry is kept.
    let mut deploy = three_pool_deployment(POOL);
    let registered = at(balancer_pool_registered(&addr(VAULT), &[addr(TOKEN0), addr(TOKEN1)]), 10);
    deploy.calls.push(call(2, 1, CallType::Call, POOL, VAULT, vec![registered.clone()]));
    deploy.receipt.as_option_mut().unwrap().logs = vec![registered];
    let input = block(vec![deploy]);

    let unverified = project(&input).unwrap().pools;
    assert_eq!(unverified.len(), 1);
    assert_eq!(
        unverified[0].pool.tokens,
        vec![addr(TOKEN0), addr(TOKEN1), addr(TOKEN2)],
        "the constructor entry wrote first"
    );

    let result = verified(&input);
    assert_pools(&result.pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);
    assert_eq!(result.dropped.curve_constructor, 1);
}

#[test]
fn a_balancer_pool_deployed_from_a_wallet_keeps_its_vault_registration() {
    // The deployment's constructor tail happens to read as a Curve pool; the
    // Vault registers the same address later in the block.
    let input = block(vec![
        three_pool_deployment(POOL),
        trx(&addr(0xee), vec![balancer_pool_registered(&addr(VAULT), &[addr(TOKEN0), addr(TOKEN1)])]),
    ]);
    assert_eq!(project(&input).unwrap().pools[0].pool.tokens.len(), 3, "project keeps the constructor entry");
    let result = verified(&input);
    assert_pools(&result.pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);
}

fn curve_plain_pool_deployed() -> Log {
    log(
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
    )
}

fn curve_meta_pool_deployed(coin: u8) -> Log {
    log(
        &addr(FACTORY),
        vec![topic0("MetaPoolDeployed(address,address,uint256,uint256,address)")],
        concat(&[word(&addr(coin)), word(&addr(0xb5)), uint(100), uint(4_000_000), word(&addr(ATTACKER))]),
    )
}

fn curve_crypto_pool_deployed(token: u8) -> Log {
    let mut words = vec![word(&addr(token)), word(&addr(TOKEN0)), word(&addr(TOKEN1))];
    words.extend(std::iter::repeat_n(uint(1), 10));
    words.push(word(&addr(0x0d)));
    log(
        &addr(FACTORY),
        vec![topic0(
            "CryptoPoolDeployed(address,address[2],uint256,uint256,uint256,uint256,uint256,uint256,uint256,uint256,uint256,uint256,address)",
        )],
        concat(&words),
    )
}

#[test]
fn a_curve_factory_pool_is_the_contract_its_call_created() {
    let result = verified(&block(vec![factory_creates(FACTORY, curve_plain_pool_deployed(), POOL)]));
    assert_pools(&result.pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);

    // Created by another contract, or not at all: no candidate.
    let mut by_other = factory_creates(FACTORY, curve_plain_pool_deployed(), POOL);
    by_other.calls[1].caller = addr(0xcc);
    assert_eq!(verified(&block(vec![by_other])).dropped.ambiguous_creation, 1);

    // Two contracts created by the emitting call: ambiguous.
    let mut two = factory_creates(FACTORY, curve_plain_pool_deployed(), POOL);
    two.calls.push(create(3, 1, FACTORY, 0x51));
    assert_eq!(verified(&block(vec![two])).dropped.ambiguous_creation, 1);

    // Without call traces.
    let mut receipt_only = factory_creates(FACTORY, curve_plain_pool_deployed(), POOL);
    receipt_only.calls.clear();
    assert_eq!(verified(&block(vec![receipt_only])).dropped.no_call_traces, 1);
}

#[test]
fn a_curve_crypto_pool_is_keyed_by_the_pool_not_its_lp_token() {
    // The crypto factory creates the LP token, then the pool.
    let input = block(vec![tx(vec![
        call(1, 0, CallType::Call, 0xf0, FACTORY, vec![at(curve_crypto_pool_deployed(0x1b), 10)]),
        create(2, 1, FACTORY, 0x1b),
        create(3, 1, FACTORY, POOL),
    ])]);
    assert_eq!(project(&input).unwrap().pools[0].address, Hex::encode(addr(0x1b)), "project keys the LP token");
    assert_pools(&verified(&input).pools, &[(&addr(POOL), pool(&[TOKEN0, TOKEN1], FACTORY))]);

    // Only the LP token created: nothing to key.
    let token_only = block(vec![factory_creates(FACTORY, curve_crypto_pool_deployed(0x1b), 0x1b)]);
    let result = verified(&token_only);
    assert!(result.pools.pools.is_empty());
    assert_eq!(result.dropped.ambiguous_creation, 1);
}

#[test]
fn a_reentrant_curve_metapool_deployment_keys_each_pool_by_its_own_call() {
    // The old Curve factory's deploy_metapool CREATEs the pool, then calls
    // the coin's approve before logging. A malicious coin (0x58) re-enters
    // deploy_metapool for coin 0x99, which CREATEs its own pool and logs first.
    let input = block(vec![tx(vec![
        call(1, 0, CallType::Call, 0xf0, ATTACKER, vec![]),
        call(2, 1, CallType::Call, ATTACKER, FACTORY, vec![at(curve_meta_pool_deployed(0x58), 30)]),
        create(3, 2, FACTORY, 0x51),
        call(4, 2, CallType::Call, FACTORY, 0x58, vec![]),
        call(5, 4, CallType::Call, 0x58, FACTORY, vec![at(curve_meta_pool_deployed(0x99), 20)]),
        create(6, 5, FACTORY, 0x52),
    ])]);
    let unverified = project(&input).unwrap().pools;
    assert_eq!(unverified.len(), 1);
    assert_eq!(
        (unverified[0].address.clone(), unverified[0].pool.tokens.clone()),
        (Hex::encode(addr(0x51)), vec![addr(0x99)]),
        "project gives the first pool the second pool's coin"
    );

    let result = verified(&input);
    assert_pools(&result.pools, &[(&addr(0x52), pool(&[0x99], FACTORY)), (&addr(0x51), pool(&[0x58], FACTORY))]);
    only(Dropped::default())(&result);
}

#[test]
fn everything_verified_equals_project_in_order_and_first_writer() {
    let mut failed = factory_creates(FACTORY, v3_pool_created(FACTORY), POOL);
    failed.status = TransactionTraceStatus::Reverted.into();
    let input = block(vec![
        failed,
        tx(vec![
            call(
                1,
                0,
                CallType::Call,
                0xf0,
                FACTORY,
                vec![
                    at(pair_created(FACTORY, TOKEN0, TOKEN1), 10),
                    at(initialize(POOL_MANAGER, uint(10), None), 11),
                    at(balancer_pool_registered(&addr(VAULT), &[addr(TOKEN2)]), 12),
                ],
            ),
            create(2, 1, FACTORY, POOL),
        ]),
        factory_creates(FACTORY, curve_plain_pool_deployed(), 0x51),
        // A later creation of the same pool, by its own emitter: the first
        // writer still wins.
        factory_creates(0xfb, pair_created(0xfb, TOKEN2, TOKEN2), POOL),
        factory_creates(FACTORY, pair_created_for(FACTORY, TOKEN1, TOKEN2, 0x53), 0x53),
    ]);

    let result = verified(&input);
    only(Dropped::default())(&result);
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
    let input = block(vec![tx(vec![
        call(
            1,
            0,
            CallType::Call,
            0xf0,
            FACTORY,
            vec![
                at(pair_created(FACTORY, TOKEN0, TOKEN1), 10),
                at(initialize(POOL_MANAGER, uint(60), None), 11),
                at(balancer_pool_registered(&addr(VAULT), &[addr(TOKEN2)]), 12),
            ],
        ),
        create(2, 1, FACTORY, POOL),
    ])]);
    let result = project_verified(&input, &Verification::default()).unwrap();
    assert_eq!(result.pools.pools.len(), 1);
    only(Dropped {
        foreign_pool_manager: 1,
        foreign_vault: 1,
        ..Default::default()
    })(&result);
    assert_eq!(result.dropped.total(), 2);
}
