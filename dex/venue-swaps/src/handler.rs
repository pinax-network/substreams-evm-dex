#![allow(clippy::not_unsafe_ptr_arg_deref)]

use substreams::errors::Error;
use substreams::store::{StoreGet, StoreGetProto, StoreNew, StoreSetIfNotExists, StoreSetIfNotExistsProto};
use substreams::Hex;

use crate::{decode, eth::Block, pb, project_on, transactions, Network, Pool};

fn store_pools(network: Network, block: Block, store: StoreSetIfNotExistsProto<Pool>) {
    for tx in transactions(&block).unwrap_or_else(|e| panic!("{e}")) {
        let logs = &tx.receipt.logs;
        for (i, log) in logs.iter().enumerate() {
            if let Some((key, pool)) = decode::creation(network, block.number, log, &logs[..i]) {
                store.set_if_not_exists(log.ordinal, format!("{}:{}", network as u64, Hex(key)), &pool);
            }
        }
    }
}

fn events(network: Network, block: Block, store: StoreGetProto<Pool>) -> Result<pb::Events, Error> {
    // Read the state at block start even on BASE blocks with no ordinals.
    // project_on itself adds only earlier creations in this block.
    Ok(project_on(network as u64, &block, |id, key| store.get_first(format!("{}:{}", id, Hex(key))))?.events)
}

// Bind each manifest to a specific chain without any user-overridable params.
#[substreams::handlers::store]
fn store_venue_pools(block: Block, store: StoreSetIfNotExistsProto<Pool>) {
    store_pools(Network::Unichain, block, store)
}

#[substreams::handlers::map]
fn map_events(block: Block, store: StoreGetProto<Pool>) -> Result<pb::Events, Error> {
    events(Network::Unichain, block, store)
}

#[substreams::handlers::store]
fn store_base_venue_pools(block: Block, store: StoreSetIfNotExistsProto<Pool>) {
    store_pools(Network::Base, block, store)
}

#[substreams::handlers::map]
fn map_base_events(block: Block, store: StoreGetProto<Pool>) -> Result<pb::Events, Error> {
    events(Network::Base, block, store)
}

#[substreams::handlers::store]
fn store_mainnet_venue_pools(block: Block, store: StoreSetIfNotExistsProto<Pool>) {
    store_pools(Network::Ethereum, block, store)
}

#[substreams::handlers::map]
fn map_mainnet_events(block: Block, store: StoreGetProto<Pool>) -> Result<pb::Events, Error> {
    events(Network::Ethereum, block, store)
}

#[substreams::handlers::store]
fn store_bsc_venue_pools(block: Block, store: StoreSetIfNotExistsProto<Pool>) {
    store_pools(Network::Bsc, block, store)
}

#[substreams::handlers::map]
fn map_bsc_events(block: Block, store: StoreGetProto<Pool>) -> Result<pb::Events, Error> {
    events(Network::Bsc, block, store)
}
