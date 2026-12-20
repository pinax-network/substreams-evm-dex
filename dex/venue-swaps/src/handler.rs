#![allow(clippy::not_unsafe_ptr_arg_deref)]

use substreams::errors::Error;
use substreams::store::{StoreGet, StoreGetProto, StoreNew, StoreSetIfNotExists, StoreSetIfNotExistsProto};
use substreams::Hex;

use crate::{decode, eth::Block, pb, project, transactions, Pool};

#[substreams::handlers::store]
fn store_venue_pools(block: Block, store: StoreSetIfNotExistsProto<Pool>) {
    for tx in transactions(&block).unwrap_or_else(|e| panic!("{e}")) {
        for log in &tx.receipt.logs {
            if let Some((key, pool)) = decode::creation(block.number, log) {
                store.set_if_not_exists(log.ordinal, Hex::encode(key), &pool);
            }
        }
    }
}

#[substreams::handlers::map]
fn map_events(block: Block, store: StoreGetProto<Pool>) -> Result<pb::Events, Error> {
    // Read the state at block start even on BASE blocks with no ordinals.
    // project itself adds only earlier creations in this block.
    Ok(project(&block, |key| store.get_first(Hex::encode(key)))?.events)
}
