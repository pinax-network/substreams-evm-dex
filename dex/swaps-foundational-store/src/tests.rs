//! The query answer's decoding, and swaps through a simulated store fed with
//! `dex/pool-store`'s entries for synthetic blocks; the swap decoding itself
//! is tested in `dex-swaps`, the verification rules in `dex-pools`.

use super::*;
use common::testing::*;
use dex_pool_store::{parse_params, Entry, Key, ETHEREUM_PARAMS};
use dex_swaps::eth::{Block, Call, CallType, Log, TransactionTrace};
use substreams::buffa_types::google::protobuf::Any;

const FACTORY: u8 = 0xfa;
const POOL: u8 = 0x50;
const TOKEN0: u8 = 0x10;
const TOKEN1: u8 = 0x11;
const ROUTER: u8 = 0x70;

fn pair_created(emitter: u8, tokens: [u8; 2]) -> Log {
    log(
        &addr(emitter),
        vec![
            topic0("PairCreated(address,address,address,uint256)"),
            word(&addr(tokens[0])),
            word(&addr(tokens[1])),
        ],
        [word(&addr(POOL)), uint(1)].concat(),
    )
}

/// A transaction calling FACTORY, which CREATEs POOL; `emitter` logs the
/// PairCreated (FACTORY for a creation the block proves).
fn creation(emitter: u8) -> TransactionTrace {
    creation_of(emitter, [TOKEN0, TOKEN1])
}

fn creation_of(emitter: u8, tokens: [u8; 2]) -> TransactionTrace {
    let mut trx = trx(&addr(FACTORY), vec![pair_created(emitter, tokens)]);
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

/// A Uniswap V2 swap on POOL, 100 TOKEN0 in for 90 TOKEN1 out.
fn swap() -> TransactionTrace {
    let swap = log(
        &addr(POOL),
        vec![
            topic0("Swap(address,uint256,uint256,uint256,uint256,address)"),
            word(&addr(ROUTER)),
            word(&addr(0x71)),
        ],
        [uint(100), uint(0), uint(0), uint(90)].concat(),
    );
    trx(&addr(ROUTER), vec![swap])
}

fn stored_pool() -> Pool {
    Pool {
        tokens: vec![addr(TOKEN0), addr(TOKEN1)],
        factory: addr(FACTORY),
    }
}

fn entry(key: &[u8], value: Any) -> Entry {
    Entry {
        key: Key { bytes: key.to_vec() }.into(),
        value: value.into(),
    }
}

fn found(entry: Entry) -> QueriedEntry {
    QueriedEntry {
        code: ResponseCode::Found.into(),
        entry: entry.into(),
    }
}

fn code(code: impl Into<substreams::buffa::EnumValue<ResponseCode>>) -> QueriedEntry {
    QueriedEntry {
        code: code.into(),
        ..Default::default()
    }
}

fn answer(entries: Vec<QueriedEntry>) -> QueriedEntries {
    QueriedEntries { entries }
}

/// A hosted Foundational Store fed with `map_pool_entries` for Ethereum, the
/// first writer of a key winning, answering `get_first` once it has processed
/// the block.
#[derive(Default)]
struct Store(HashMap<Vec<u8>, Entry>);

impl Store {
    fn process(&mut self, block: &Block) {
        let verification = parse_params(ETHEREUM_PARAMS).unwrap();
        let (entries, _) = dex_pool_store::project(block, &verification).unwrap();
        // The store keeps a key's first value because the pool store sets
        // `if_not_exist`: without it, the server's cache would answer with a
        // later write.
        assert!(entries.entries.is_empty() || entries.if_not_exist);
        for entry in entries.entries {
            let key = entry.key.as_option().unwrap().bytes.clone();
            self.0.entry(key).or_insert(entry);
        }
    }

    fn get_first(&self, keys: &[Vec<u8>]) -> QueriedEntries {
        answer(
            keys.iter()
                .map(|key| match self.0.get(key) {
                    Some(entry) => found(entry.clone()),
                    None => code(ResponseCode::NotFound),
                })
                .collect(),
        )
    }

    /// What `map_events` emits for `block`: the host answers once the store
    /// has processed it.
    fn map_events(&mut self, block: &Block) -> pb::Events {
        self.process(block);
        let keys = pool_keys(block).unwrap();
        let answer = self.get_first(&keys);
        dex_swaps::project(block, &pools(keys, answer).unwrap()).unwrap()
    }
}

#[test]
fn the_manifest_reads_the_pool_store_and_its_value_type() {
    let manifest = include_str!("../substreams.yaml");
    assert!(manifest.contains(&format!("\n      - foundational-store: {POOL_STORE}\n")));
    let pool_store = include_str!("../../pool-store/substreams.yaml");
    assert!(pool_store.contains("\n  name: evm_dex_pool_store\n"));
    assert!(pool_store.contains("\n  - name: map_pool_entries\n"));
    assert_eq!(POOL_TYPE_URL, dex_pool_store::POOL_TYPE_URL);
}

#[test]
fn a_swap_reads_its_pool_from_the_store() {
    let mut store = Store::default();
    assert_eq!(
        store.map_events(&block(vec![creation(FACTORY)])).transactions.len(),
        1,
        "the creation's Initialize"
    );
    let events = store.map_events(&block(vec![swap()]));
    let expected = dex_swaps::project(&block(vec![swap()]), &HashMap::from([(addr(POOL), stored_pool())])).unwrap();
    assert_eq!(events, expected);
    assert_eq!(events.transactions.len(), 1);
    assert_eq!(events.transactions[0].logs.len(), 1);
}

#[test]
fn a_pool_created_in_the_same_block_is_found() {
    let events = Store::default().map_events(&block(vec![creation(FACTORY), swap()]));
    let expected = dex_swaps::project(&block(vec![creation(FACTORY), swap()]), &HashMap::from([(addr(POOL), stored_pool())])).unwrap();
    assert_eq!(events, expected);
    assert_eq!(events.transactions.len(), 2);
}

#[test]
fn a_pool_whose_creation_the_block_does_not_prove_has_no_swaps() {
    // The PairCreated comes from another contract than the one that created
    // POOL: dex/pool-store writes nothing, so the swap has no pool. dex/swaps,
    // reading dex-pools' store_pools, would decode it.
    let mut store = Store::default();
    store.map_events(&block(vec![creation(0xa7)]));
    assert_eq!(store.map_events(&block(vec![swap()])), pb::Events::default());
    let unverified = dex_swaps::project(&block(vec![swap()]), &HashMap::from([(addr(POOL), stored_pool())])).unwrap();
    assert_eq!(unverified.transactions.len(), 1);
}

#[test]
fn a_later_creation_of_the_same_pool_does_not_replace_it() {
    // A second creation of POOL that the block proves (a re-created
    // contract), with other tokens: the pool store emits it, the simulated
    // store, like the server's `if_not_exist`, keeps the first, and swaps
    // keep the first tokens.
    let mut store = Store::default();
    store.map_events(&block(vec![creation(FACTORY)]));
    let again = block(vec![creation_of(FACTORY, [0x20, 0x21])]);
    let (entries, _) = dex_pool_store::project(&again, &parse_params(ETHEREUM_PARAMS).unwrap()).unwrap();
    assert_eq!(entries.entries.len(), 1, "the second creation is verified");
    store.map_events(&again);
    let expected = dex_swaps::project(&block(vec![swap()]), &HashMap::from([(addr(POOL), stored_pool())])).unwrap();
    assert_eq!(store.map_events(&block(vec![swap()])), expected);
}

#[test]
fn keys_are_the_ones_project_reads_sorted() {
    let swaps = block(vec![swap(), creation(FACTORY), swap()]);
    let keys = pool_keys(&swaps).unwrap();
    let mut expected: Vec<Vec<u8>> = dex_swaps::pool_keys(&swaps).into_iter().collect();
    expected.sort();
    assert_eq!(keys, expected);
    assert_eq!(keys, vec![addr(POOL), addr(FACTORY)]);
    assert_eq!(pool_keys(&block(vec![trx(&addr(ROUTER), vec![])])).unwrap(), Vec::<Vec<u8>>::new());

    // Enough emitters that hash order is almost never sorted by chance.
    let emitters = [0x90, 0x20, 0x70, 0x31, 0x55, 0x12, 0xee, 0x01, 0xc4, 0x3a];
    let transfer = |emitter: u8| log(&addr(emitter), vec![topic0("Transfer(address,address,uint256)")], vec![]);
    let keys = pool_keys(&block(vec![trx(&addr(ROUTER), emitters.map(transfer).to_vec())])).unwrap();
    assert!(keys.windows(2).all(|pair| pair[0] < pair[1]), "{keys:?}");
    assert_eq!(keys.len(), emitters.len());
}

#[test]
fn a_successful_transaction_without_a_receipt_fails_the_block() {
    let error = pool_keys(&block(vec![swap(), without_receipt(swap())])).unwrap_err().to_string();
    assert_eq!(error, "successful transaction has no receipt");
    // A failed transaction is not read, receipt or not.
    let keys = pool_keys(&block(vec![swap(), without_receipt(failed(swap()))])).unwrap();
    assert_eq!(keys, vec![addr(POOL)]);
}

#[test]
fn found_entries_give_pools_and_missing_ones_none() {
    let pool = Any::pack(&stored_pool(), POOL_TYPE_URL);
    let keys = vec![addr(1), addr(2), addr(3), addr(4)];
    let without_key = Entry {
        value: pool.clone().into(),
        ..Default::default()
    };
    let pools = pools(
        keys,
        answer(vec![
            found(entry(&addr(1), pool)),
            code(ResponseCode::NotFound),
            code(ResponseCode::NotFoundFinalize),
            found(without_key),
        ]),
    )
    .unwrap();
    assert_eq!(pools, HashMap::from([(addr(1), stored_pool()), (addr(4), stored_pool())]));
    assert_eq!(super::pools(vec![], answer(vec![])).unwrap(), HashMap::new());
}

#[test]
fn an_answer_the_store_does_not_give_fails_the_block() {
    let pool = Any::pack(&stored_pool(), POOL_TYPE_URL);
    let key = addr(1);
    let rejects = |queried: QueriedEntry, message: &str| {
        let error = pools(vec![key.clone()], answer(vec![queried])).unwrap_err().to_string();
        assert!(error.contains(message), "{error:?} should name {message:?}");
        assert!(
            error.contains(POOL_STORE) && error.contains(&format!("0x{}", substreams::Hex::encode(&key))),
            "{error:?}"
        );
    };
    rejects(code(ResponseCode::Unspecified), "response code 0");
    rejects(code(3), "response code 3");
    rejects(code(ResponseCode::Found), "without an entry");
    rejects(
        found(Entry {
            key: Key { bytes: key.clone() }.into(),
            ..Default::default()
        }),
        "without a value",
    );
    rejects(
        found(entry(&addr(2), pool.clone())),
        &format!("under key 0x{}", substreams::Hex::encode(addr(2))),
    );
    rejects(
        found(entry(&key, Any::pack(&stored_pool(), "type.googleapis.com/dex.swaps.v1.Swap"))),
        "of type \"type.googleapis.com/dex.swaps.v1.Swap\"",
    );
    let truncated = Any {
        type_url: POOL_TYPE_URL.into(),
        value: vec![0x0a, 0x05, 0x01].into(),
        ..Default::default()
    };
    rejects(found(entry(&key, truncated)), "does not decode");

    let error = pools(vec![key.clone(), addr(2)], answer(vec![found(entry(&key, pool))]))
        .unwrap_err()
        .to_string();
    assert_eq!(error, format!("{POOL_STORE} answered 1 entries for 2 keys"));
    let pool = Any::pack(&stored_pool(), POOL_TYPE_URL);
    let error = pools(vec![key.clone()], answer(vec![found(entry(&key, pool)), code(ResponseCode::NotFound)]))
        .unwrap_err()
        .to_string();
    assert_eq!(error, format!("{POOL_STORE} answered 2 entries for 1 keys"));
}
