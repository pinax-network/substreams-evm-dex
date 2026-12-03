//! Foundational-store entries for DEX pools that the block proves: a pool's
//! tokens and factory, keyed by its raw address (Uniswap V4: its 32-byte pool
//! id), from [`dex_pools::project_verified`].
//!
//! A hosted Foundational Store keeps the first value written for each key
//! forever, so a forged creation event would poison a real pool for good.
//! `project_verified` keeps a creation only when the block proves it; see the
//! package README for the rules. Entries are written in `dex-pools`'s
//! transaction and log order, the order its `store_pools` and `project` use.
//!
//! [`project`] builds the entries without the Substreams runtime;
//! [`parse_params`] reads the module parameters. The `map_pool_entries`
//! handler exists only in the WASM build.

use std::collections::BTreeSet;

use dex_pools::{eth::Block, Pool};
pub use dex_pools::{Dropped, Verification};
use substreams::buffa_types::google::protobuf::Any;
use substreams::errors::Error;
/// The foundational-store messages [`project`] returns.
pub use substreams::pb::sf::substreams::foundational_store::model::v2::{Entry, Key, SinkEntries};
use substreams::Hex;

/// The type URL of each entry's value, a `dex.foundational_store.v1.Pool`.
pub const POOL_TYPE_URL: &str = "type.googleapis.com/dex.foundational_store.v1.Pool";

/// The manifest's parameters, for Ethereum: the Uniswap V4 PoolManager, the
/// Balancer V3 Vault, and the PancakeSwap V3 factory with its pool deployer.
pub const ETHEREUM_PARAMS: &str = "uniswap_v4_pool_managers=0x000000000004444c5dc75cb358380d2e3de08a90\
&balancer_v3_vaults=0xba1333333333a1ba1108e8412f11850a5c319ba9\
&deployers=0x0bfbcf9fa4f9c56b0f40a671ad40e0805a091865:0x41ff9aa7e16b8b1a8a8dc4f0efacd93d02d071c9";

const KEYS: [&str; 3] = ["uniswap_v4_pool_managers", "balancer_v3_vaults", "deployers"];

/// Reads `map_pool_entries`'s parameters: exactly the three keys
/// `uniswap_v4_pool_managers`, `balancer_v3_vaults` and `deployers`, in any
/// order, joined by `&`, each once. A value is a comma-separated list, empty
/// for none. Addresses are `0x` and 40 lowercase hex digits, so each
/// configuration has one spelling (the module hash covers the parameters); a
/// deployer entry is `factory:deployer`. Duplicates, spaces and anything else
/// are rejected.
///
/// # Errors
///
/// On any parameter that does not follow these rules.
pub fn parse_params(params: &str) -> Result<Verification, Error> {
    let mut values: [Option<&str>; 3] = [None; 3];
    for part in params.split('&') {
        let (key, value) = part.split_once('=').ok_or_else(|| Error::msg(format!("parameter {part:?} is not key=value")))?;
        let slot = KEYS
            .iter()
            .position(|known| *known == key)
            .ok_or_else(|| Error::msg(format!("unknown parameter {key:?}")))?;
        if values[slot].replace(value).is_some() {
            return Err(Error::msg(format!("parameter {key:?} given twice")));
        }
    }
    let [Some(pool_managers), Some(vaults), Some(deployers)] = values else {
        return Err(Error::msg(format!("parameters must set each of {}", KEYS.join(", "))));
    };
    Ok(Verification {
        uniswap_v4_pool_managers: addresses(KEYS[0], pool_managers)?,
        balancer_v3_vaults: addresses(KEYS[1], vaults)?,
        deployers: list(KEYS[2], deployers, |item| {
            let (factory, deployer) = item
                .split_once(':')
                .ok_or_else(|| Error::msg(format!("deployer {item:?} is not factory:deployer")))?;
            Ok((address(factory)?, address(deployer)?))
        })?,
    })
}

fn addresses(key: &str, value: &str) -> Result<BTreeSet<[u8; 20]>, Error> {
    list(key, value, address)
}

fn list<T: Ord>(key: &str, value: &str, item: impl Fn(&str) -> Result<T, Error>) -> Result<BTreeSet<T>, Error> {
    let mut set = BTreeSet::new();
    if value.is_empty() {
        return Ok(set);
    }
    for part in value.split(',') {
        if !set.insert(item(part)?) {
            return Err(Error::msg(format!("{key} lists {part:?} twice")));
        }
    }
    Ok(set)
}

fn address(value: &str) -> Result<[u8; 20], Error> {
    let invalid = || Error::msg(format!("{value:?} is not 0x and 40 lowercase hex digits"));
    let digits = value.strip_prefix("0x").ok_or_else(invalid)?;
    if digits.len() != 40 || !digits.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(invalid());
    }
    let bytes = Hex::decode(digits).map_err(|_| invalid())?;
    <[u8; 20]>::try_from(bytes.as_slice()).map_err(|_| invalid())
}

/// The entries `map_pool_entries` emits for one block, and the creations it
/// left out: a `Pool` per verified pool creation, in `dex-pools`'s write
/// order, first verified write per key, with `if_not_exist` set (the first
/// writer of a key wins in the store too); the empty default when the block
/// created no verified pool.
///
/// # Errors
///
/// As [`dex_pools::project_verified`]: when a successful transaction has
/// neither call traces nor a receipt.
pub fn project(block: &Block, verification: &Verification) -> Result<(SinkEntries, Dropped), Error> {
    let verified = dex_pools::project_verified(block, verification)?;
    let mut entries = Vec::with_capacity(verified.pools.pools.len());
    for created in verified.pools.pools {
        let key = Hex::decode(&created.address).map_err(|_| Error::msg("dex-pools returned a key that is not hex"))?;
        let pool = created.pool.as_option().cloned().unwrap_or_default();
        entries.push(Entry {
            key: Key { bytes: key }.into(),
            value: Any::pack(
                &Pool {
                    tokens: pool.tokens,
                    factory: pool.factory,
                },
                POOL_TYPE_URL,
            )
            .into(),
        });
    }
    if entries.is_empty() {
        return Ok((SinkEntries::default(), verified.dropped));
    }
    Ok((SinkEntries { entries, if_not_exist: true }, verified.dropped))
}

// Only the WASM build exports the package's map_pool_entries.
#[cfg(target_arch = "wasm32")]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
mod handler {
    use super::*;

    /// `params` names the chain's trusted contracts (see [`parse_params`]);
    /// the manifest's are Ethereum's.
    #[substreams::handlers::map]
    fn map_pool_entries(params: String, block: Block) -> Result<SinkEntries, Error> {
        let verification = parse_params(&params)?;
        let (entries, dropped) = project(&block, &verification)?;
        if dropped.total() > 0 {
            substreams::log::info!("dropped unverified pool creations: {:?}", dropped);
        }
        Ok(entries)
    }
}

#[cfg(test)]
mod tests;
