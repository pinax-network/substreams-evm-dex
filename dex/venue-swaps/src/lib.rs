//! Additional, independently attributed swaps for Ethereum, Base, BSC and Unichain.
//!
//! Read successful receipt logs in block order. Supply only the previous
//! block's state to [`project`]. The projection includes first creations for
//! the caller to persist after accepting a block. The WASM package maintains
//! the same state in its own store.

mod decode;
mod deployments;
#[cfg(target_arch = "wasm32")]
mod handler;
mod network;
mod unichain;

use std::collections::BTreeMap;

use common::create::{CreateLog, CreateTransaction};
pub use proto::pb::dex::{foundational_store::v1::Pool, swaps::v1 as pb};
use substreams::errors::Error;
use substreams_abis::dex::pancakeswap::v3 as pancake_v3;
use substreams_abis::dex::uniswap::{v2, v3, v4};
pub use substreams_ethereum::pb::eth::v2 as eth;

use eth::{Block, Log};
use network::Network;
use unichain::MANAGER;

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
    AeroSlipstream = 19,
    AerodromeSlipstream = 20,
    PancakeswapV3 = 21,
    SupernovaAlgebra = 22,
    Metric = 23,
    CurveCryptoNg = 24,
    BalancerV1 = 25,
    BalancerV2 = 26,
    Fluid = 27,
    DodoV2 = 28,
    MaverickV2 = 29,
    Algebra = 30,
    VelodromeClassic = 31,
    RingV2 = 32,
    Goliath = 33,
    DyorPump = 34,
}

/// Decoded swaps and the new first-writer state of one block.
pub struct Projection {
    pub chain_id: u64,
    pub events: pb::Events,
    /// Address for factory pools, full 32-byte ID for manager and vault pools.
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
    project_on(Network::Unichain as u64, block, |_, key| prior(key))
}

/// Project with an explicit EVM chain ID. The lookup's first argument and
/// [`Projection::chain_id`] identify the registry for both reads and writes.
/// Only use the registry built by this package for the same chain.
///
/// # Errors
///
/// An unsupported chain ID, a missing receipt or out-of-order logs.
pub fn project_on(chain_id: u64, block: &Block, prior: impl Fn(u64, &[u8]) -> Option<Pool>) -> Result<Projection, Error> {
    let network = match chain_id {
        1 => Network::Ethereum,
        56 => Network::Bsc,
        8453 => Network::Base,
        130 => Network::Unichain,
        _ => return Err(Error::msg("unsupported venue swaps chain ID")),
    };
    let mut pools = BTreeMap::new();
    let mut events = pb::Events::default();
    for tx in transactions(block)? {
        let mut transaction = pb::Transaction::create_transaction(tx);
        let logs = &tx.receipt.logs;
        for (i, log) in logs.iter().enumerate() {
            if let Some((key, pool)) = decode::creation(network, block.number, log, &logs[..i]) {
                if prior(chain_id, &key).is_none() {
                    pools.entry(key).or_insert(pool);
                }
            } else if let Some(swap) = trade(network, block.number, log, &logs[..i], logs.get(i + 1), &tx.from, |key| {
                pools.get(key).cloned().or_else(|| prior(chain_id, key))
            }) {
                transaction.logs.push(pb::Log::create_log(log, swap.into()));
            }
        }
        if !transaction.logs.is_empty() {
            events.transactions.push(transaction);
        }
    }
    Ok(Projection { chain_id, events, pools })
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

fn trade(
    network: Network,
    number: u64,
    log: &Log,
    earlier: &[Log],
    next: Option<&Log>,
    user: &[u8],
    lookup: impl FnOnce(&[u8]) -> Option<Pool>,
) -> Option<pb::Swap> {
    let (venue, key, pool, amounts) = if network == Network::Unichain && log.address == MANAGER {
        let anchor = v4::poolmanager::events::Swap::match_and_decode_strict(log)?;
        if !anchor.amount0.is_zero() || !anchor.amount1.is_zero() {
            return None;
        }
        let hook = unichain::hook(number, &anchor.id)?;
        let pool = lookup(&anchor.id)?;
        if pool.factory != MANAGER {
            return None;
        }
        let amounts = decode::hook_amounts(hook, earlier, log.block_index, &anchor.sender, &pool)?;
        (hook.venue, anchor.id.to_vec(), pool, amounts)
    } else if network == Network::Unichain && decode::EulerSwap::match_log(log) {
        let hook = unichain::direct_euler(number, &log.address)?;
        let amounts = decode::direct_euler_amounts(hook, log, next)?;
        let pool = lookup(&hook.pool)?;
        if pool.factory != MANAGER {
            return None;
        }
        (hook.venue, hook.pool.to_vec(), pool, amounts)
    } else if network != Network::Unichain && pancake_v3::pool::events::Swap::match_log(log) {
        let pool = lookup(&log.address)?;
        if !network.pancake_v3(number, &pool.factory) {
            return None;
        }
        let amounts = decode::pancake_v3(log)?;
        (Venue::PancakeswapV3, log.address.clone(), pool, amounts)
    } else if network != Network::Bsc && v3::pool::events::Swap::match_log(log) {
        let pool = lookup(&log.address)?;
        let venue = if deployments::deployment(network, number, &pool.factory) == Some(Venue::SupernovaAlgebra) {
            Venue::SupernovaAlgebra
        } else {
            network.slipstream(number, &pool.factory)?
        };
        let amounts = decode::slipstream(log)?;
        (venue, log.address.clone(), pool, amounts)
    } else if network == Network::Unichain && v2::pair::events::Swap::match_log(log) && number >= unichain::DYOR_START {
        let pool = lookup(&log.address)?;
        let venue = network.v2(number, &pool.factory)?;
        let amounts = decode::v2_pair(log)?;
        (venue, log.address.clone(), pool, amounts)
    } else if matches!(network, Network::Ethereum | Network::Unichain) {
        return deployments::trade(network, number, log, user, lookup);
    } else {
        return None;
    };
    let [a, b] = pool.tokens.as_slice() else {
        return None;
    };
    if user.len() != 20 || !decode::ordered(a, b) || !decode::valid_pump(venue, &key, a, b) {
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
