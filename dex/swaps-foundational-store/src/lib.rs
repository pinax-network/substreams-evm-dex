//! `dex-swaps`' `map_events`, with pool metadata from the hosted Foundational
//! Store `evm_dex_pool_store@v0.9.0` instead of `dex-pools`' `store_pools`.
//!
//! The store holds the `map_pool_entries` entries of `dex/pool-store` v0.9.0:
//! each verified pool's tokens and factory, keyed by its raw address (Uniswap
//! V4: its 32-byte pool id). Each block makes one batched `get_first` query
//! for the keys [`dex_swaps::project`] reads ([`pool_keys`]), and [`pools`]
//! turns the answer into the map `project` takes, as substreams-evm
//! `dex-swaps` v0.7.0 read `evm_dex_foundational_store@v0.6.0`. The decoding
//! is `dex-swaps`' own. The `map_events` handler exists only in the WASM
//! build.

use std::collections::HashMap;

pub use dex_swaps::{eth, pb, Pool};
use substreams::errors::Error;
/// The query answer [`pools`] reads.
pub use substreams::pb::sf::substreams::foundational_store::model::v2::{QueriedEntries, QueriedEntry, ResponseCode};

/// The Foundational Store `map_events` reads, as the manifest names it.
pub const POOL_STORE: &str = "evm_dex_pool_store@v0.9.0";

/// The type URL of the store's values, a `dex.foundational_store.v1.Pool`.
pub const POOL_TYPE_URL: &str = "type.googleapis.com/dex.foundational_store.v1.Pool";

/// The keys to query for `block`: those [`dex_swaps::project`] looks up,
/// sorted, so the query does not depend on hash order.
///
/// # Errors
///
/// When a successful transaction has no receipt, as `project` does: the keys
/// come from the receipts' logs.
pub fn pool_keys(block: &eth::Block) -> Result<Vec<Vec<u8>>, Error> {
    if block.transactions().any(|tx| tx.receipt.is_unset()) {
        return Err(Error::msg("successful transaction has no receipt"));
    }
    let mut keys: Vec<Vec<u8>> = dex_swaps::pool_keys(block).into_iter().collect();
    keys.sort_unstable();
    Ok(keys)
}

/// The pools in the store's answer to a query for `keys`, by key.
///
/// The answer must hold one entry per key, in order. `Found` gives the
/// pool; `NotFound` and `NotFoundFinalize` give none, so `project` treats
/// the address as an unknown pool.
///
/// # Errors
///
/// When the answer is not one the store gives for this query, so the block
/// fails instead of losing its swaps silently: another number of entries, an
/// unspecified or unknown code, a found entry without a value or under another
/// key, a value of another type, or one that does not decode.
pub fn pools(keys: Vec<Vec<u8>>, answer: QueriedEntries) -> Result<HashMap<Vec<u8>, Pool>, Error> {
    if answer.entries.len() != keys.len() {
        return Err(Error::msg(format!(
            "{POOL_STORE} answered {} entries for {} keys",
            answer.entries.len(),
            keys.len()
        )));
    }
    let mut pools = HashMap::new();
    for (key, queried) in keys.into_iter().zip(answer.entries) {
        if let Some(pool) = pool(&key, queried)? {
            pools.insert(key, pool);
        }
    }
    Ok(pools)
}

fn pool(key: &[u8], queried: QueriedEntry) -> Result<Option<Pool>, Error> {
    let invalid = |what: &str| Error::msg(format!("{POOL_STORE}: {what} for key 0x{}", substreams::Hex::encode(key)));
    match queried.code.as_known() {
        Some(ResponseCode::RESPONSE_CODE_FOUND) => {}
        Some(ResponseCode::RESPONSE_CODE_NOT_FOUND | ResponseCode::RESPONSE_CODE_NOT_FOUND_FINALIZE) => return Ok(None),
        Some(ResponseCode::RESPONSE_CODE_UNSPECIFIED) | None => {
            return Err(invalid(&format!("response code {}", queried.code.to_i32())));
        }
    }
    let entry = queried.entry.as_option().ok_or_else(|| invalid("a found entry without an entry"))?;
    if let Some(found) = entry.key.as_option() {
        if found.bytes != key {
            return Err(invalid(&format!("an entry under key 0x{}", substreams::Hex::encode(&found.bytes))));
        }
    }
    let value = entry.value.as_option().ok_or_else(|| invalid("a found entry without a value"))?;
    match value.unpack_if::<Pool>(POOL_TYPE_URL) {
        Ok(Some(pool)) => Ok(Some(pool)),
        Ok(None) => Err(invalid(&format!("a value of type {:?}", value.type_url))),
        Err(error) => Err(invalid(&format!("a value that does not decode ({error})"))),
    }
}

// Only the WASM build exports the package's map_events.
#[cfg(target_arch = "wasm32")]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
mod handler {
    use super::*;
    use substreams::store::FoundationalStore;

    /// One `get_first` query per block for every key `project` reads: each
    /// key's first value, whatever block stored it. The Substreams host
    /// answers once the store has processed this block, so a pool created in
    /// it is found, as with `store_pools`. Not `get`: the store server writes
    /// an entry it flushed while following the head at the flush's block,
    /// so `get` would miss it for the blocks before (README, "Why not `get`").
    #[substreams::handlers::map]
    fn map_events(block: eth::Block, store: FoundationalStore) -> Result<pb::Events, Error> {
        let keys = pool_keys(&block)?;
        let answer = store.get_first(&keys);
        dex_swaps::project(&block, &pools(keys, answer)?)
    }
}

#[cfg(test)]
mod tests;
