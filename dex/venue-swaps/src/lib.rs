//! Additional, independently attributed swaps for Unichain.
//!
//! Read successful receipt logs in block order. Supply only the previous
//! block's state to [`project`]. The projection includes first creations for
//! the caller to persist after accepting a block. The WASM package maintains
//! the same state in its own store.

mod decode;
#[cfg(target_arch = "wasm32")]
mod handler;
mod unichain;

use std::collections::BTreeMap;

use common::create::{CreateLog, CreateTransaction};
pub use proto::pb::dex::{foundational_store::v1::Pool, swaps::v1 as pb};
use substreams::errors::Error;
use substreams_abis::dex::uniswap::{v2, v3, v4};
pub use substreams_ethereum::pb::eth::v2 as eth;
use substreams_ethereum::Event;

use eth::{Block, Log};
use unichain::{DYOR_FACTORY, MANAGER, VELO_FACTORY};

/// Additional values in the package's dex.swaps.v1.Protocol descriptor.
/// The shared Rust binding retains additive values as open protobuf enums.
/// Use `swap.protocol.to_i32()` to read them with that binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Venue {
    VelodromeSlipstream = 15,
    DyorswapV2 = 16,
    Eulerswap = 17,
    Erc4626Hook = 18,
}

/// Decoded swaps and the new first-writer state of one Unichain block.
pub struct Projection {
    pub events: pb::Events,
    /// Address for factory pools, 32-byte PoolId for the single approved manager.
    pub pools: BTreeMap<Vec<u8>, Pool>,
}

/// Project a Unichain block using a read-only lookup of pools at its start.
/// Persist [`Projection::pools`] in block order using insert-if-absent. Do not
/// seed this lookup from the legacy store, which accepts other deployments.
///
/// # Errors
///
/// A successful transaction has no receipt or logs are out of block order.
pub fn project(block: &Block, prior: impl Fn(&[u8]) -> Option<Pool>) -> Result<Projection, Error> {
    let mut pools = BTreeMap::new();
    let mut events = pb::Events::default();
    for tx in transactions(block)? {
        let mut transaction = pb::Transaction::create_transaction(tx);
        let mut previous = None;
        for log in &tx.receipt.logs {
            if let Some((key, pool)) = decode::creation(block.number, log) {
                if prior(&key).is_none() {
                    pools.entry(key).or_insert(pool);
                }
            } else if let Some(swap) = trade(block.number, log, previous, &tx.from, |key| pools.get(key).cloned().or_else(|| prior(key))) {
                transaction.logs.push(pb::Log::create_log(log, swap.into()));
            }
            previous = Some(log);
        }
        if !transaction.logs.is_empty() {
            events.transactions.push(transaction);
        }
    }
    Ok(Projection { events, pools })
}

fn transactions(block: &Block) -> Result<impl Iterator<Item = &eth::TransactionTrace>, Error> {
    let mut index = None;
    for tx in block.transactions() {
        let receipt = tx.receipt.as_option().ok_or_else(|| Error::msg("successful transaction has no receipt"))?;
        for log in &receipt.logs {
            if index.is_some_and(|i| i >= log.block_index) {
                return Err(Error::msg("receipt logs out of block order"));
            }
            index = Some(log.block_index);
        }
    }
    Ok(block.transactions())
}

fn trade(number: u64, log: &Log, previous: Option<&Log>, user: &[u8], lookup: impl FnOnce(&[u8]) -> Option<Pool>) -> Option<pb::Swap> {
    let (venue, key, pool, amounts) = if log.address == MANAGER {
        let anchor = v4::poolmanager::events::Swap::match_and_decode(log)?;
        if !anchor.amount0.is_zero() || !anchor.amount1.is_zero() {
            return None;
        }
        let hook = unichain::hook(number, &anchor.id)?;
        let pool = lookup(&anchor.id)?;
        if pool.factory != MANAGER {
            return None;
        }
        let amounts = decode::hook_amounts(hook, previous?, log)?;
        (hook.venue, anchor.id.to_vec(), pool, amounts)
    } else if v3::pool::events::Swap::match_log(log) && number >= unichain::VELO_START {
        let pool = lookup(&log.address)?;
        if pool.factory != VELO_FACTORY {
            return None;
        }
        let amounts = decode::slipstream(log)?;
        (Venue::VelodromeSlipstream, log.address.clone(), pool, amounts)
    } else if v2::pair::events::Swap::match_log(log) && number >= unichain::DYOR_START {
        let pool = lookup(&log.address)?;
        if pool.factory != DYOR_FACTORY {
            return None;
        }
        let amounts = decode::dyorswap(log)?;
        (Venue::DyorswapV2, log.address.clone(), pool, amounts)
    } else {
        return None;
    };
    let [a, b] = pool.tokens.as_slice() else {
        return None;
    };
    if user.len() != 20 || !decode::ordered(a, b) {
        return None;
    }
    let (input, output) = if amounts.zero_in { (a, b) } else { (b, a) };
    Some(pb::Swap {
        protocol: (venue as i32).into(),
        factory: pool.factory,
        pool: key,
        user: user.to_vec(),
        input_token: input.clone(),
        input_amount: amounts.input,
        output_token: output.clone(),
        output_amount: amounts.output,
    })
}
