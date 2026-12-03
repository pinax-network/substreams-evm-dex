//! Pool creations a store can trust: [`project_verified`] keeps an entry only
//! when the block itself proves it.
//!
//! [`project`](crate::project) records every matching creation event, from any
//! contract, and the first writer of a key wins. Uniswap V2/V3 pair addresses
//! (CREATE2) and V4 pool ids are predictable, so a contract can emit a creation
//! event for a pool that does not exist yet, naming other tokens, and a store
//! that keeps the first value would keep it forever. `project_verified` drops
//! such an entry before the first-writer rule applies, so the real creation
//! still wins.

use std::collections::{BTreeSet, HashSet};

use substreams::errors::Error;
use substreams::Hex;
use substreams_abis::dex::{balancer::v3::vault::events::PoolRegistered, uniswap::v4::poolmanager::events::Initialize};
use substreams_ethereum::pb::eth::v2::{Block, CallType, Log, TransactionTrace};
use substreams_ethereum::Event;
use tiny_keccak::{Hasher, Keccak};

use crate::{trx_entries, Pool, PoolCreated, PoolEntry, Pools, Source};

/// The per-chain contracts [`project_verified`] trusts. Addresses are 20 bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verification {
    /// Uniswap V4 PoolManagers whose `Initialize` logs are kept.
    pub uniswap_v4_pool_managers: BTreeSet<[u8; 20]>,
    /// Balancer V3 Vaults whose `PoolRegistered` logs are kept.
    pub balancer_v3_vaults: BTreeSet<[u8; 20]>,
    /// `(factory, deployer)` pairs for factories that create their pools through
    /// a separate deployer contract, such as PancakeSwap V3: a pool the
    /// deployer created counts as created by the factory.
    pub deployers: BTreeSet<([u8; 20], [u8; 20])>,
}

/// Entries [`project_verified`] dropped, by reason, before the first-writer
/// rule: a dropped entry is counted even when a verified entry already holds
/// its key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dropped {
    /// A pool that is a contract, which neither its event's emitter nor a
    /// deployer configured for that emitter created in this transaction.
    pub not_created_by_emitter: u64,
    /// A pool that is a contract, in a transaction without call traces, where
    /// its creation cannot be checked.
    pub no_call_traces: u64,
    /// A Uniswap V4 `Initialize` from a contract that is not a configured
    /// PoolManager.
    pub foreign_pool_manager: u64,
    /// A Uniswap V4 `Initialize` whose pool id is not the hash of the pool key
    /// it carries.
    pub pool_id_mismatch: u64,
    /// A Balancer V3 `PoolRegistered` from a contract that is not a configured
    /// Vault.
    pub foreign_vault: u64,
}

impl Dropped {
    /// All dropped entries.
    pub fn total(&self) -> u64 {
        self.not_created_by_emitter + self.no_call_traces + self.foreign_pool_manager + self.pool_id_mismatch + self.foreign_vault
    }
}

/// What [`project_verified`] returns for a block.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verified {
    /// The verified pools, in the order and shape [`project`](crate::project)
    /// returns: write order, first verified write per pool kept.
    pub pools: Pools,
    /// The entries left out, by reason.
    pub dropped: Dropped,
}

/// The pools first created in `block` that the block proves, in
/// [`project`](crate::project)'s write order, keeping the first verified write
/// of each pool. When every entry verifies, the pools equal `project`'s.
///
/// An entry is kept when:
///
/// - **its pool is a contract** (Uniswap V1/V2/V3, Kyber Elastic, Aerodrome,
///   TraderJoe, Bancor, SunPump, the Curve factory events): a successful CREATE
///   or CREATE2 call of the same transaction created the key, and that call's
///   caller is the event's emitter or a deployer configured for it in
///   [`Verification::deployers`]. A transaction without call traces proves
///   nothing, so these entries are dropped there;
/// - **it is a Curve pool read from constructor arguments**: its key is the
///   contract the transaction itself deployed;
/// - **it is a Uniswap V4 `Initialize`**: the emitter is a configured
///   PoolManager, and the pool id equals
///   `keccak256(abi.encode(currency0, currency1, fee, tickSpacing, hooks))` of
///   the event's own fields;
/// - **it is a Balancer V3 `PoolRegistered`**: the emitter is a configured
///   Vault.
///
/// # Errors
///
/// As [`project`](crate::project): when a successful transaction has neither
/// call traces nor a receipt.
pub fn project_verified(block: &Block, verification: &Verification) -> Result<Verified, Error> {
    let mut seen = HashSet::new();
    let mut pools = Vec::new();
    let mut dropped = Dropped::default();
    for trx in block.transactions() {
        let entries = trx_entries(trx)?;
        if entries.is_empty() {
            continue;
        }
        let creations = creations(trx);
        for (entry, source) in entries {
            if let Err(reason) = verify(&entry, &source, trx, &creations, verification) {
                reason.count(&mut dropped);
                continue;
            }
            let address = Hex::encode(&entry.address);
            if seen.insert(address.clone()) {
                pools.push(PoolCreated {
                    address,
                    pool: Pool {
                        tokens: entry.tokens,
                        factory: entry.factory,
                    }
                    .into(),
                });
            }
        }
    }
    Ok(Verified {
        pools: Pools { pools },
        dropped,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    NotCreatedByEmitter,
    NoCallTraces,
    ForeignPoolManager,
    PoolIdMismatch,
    ForeignVault,
}

impl Reason {
    fn count(self, dropped: &mut Dropped) {
        let counter = match self {
            Self::NotCreatedByEmitter => &mut dropped.not_created_by_emitter,
            Self::NoCallTraces => &mut dropped.no_call_traces,
            Self::ForeignPoolManager => &mut dropped.foreign_pool_manager,
            Self::PoolIdMismatch => &mut dropped.pool_id_mismatch,
            Self::ForeignVault => &mut dropped.foreign_vault,
        };
        *counter += 1;
    }
}

/// `(created address, caller)` of the transaction's successful CREATE and
/// CREATE2 calls (Firehose reports both as `Create`).
fn creations(trx: &TransactionTrace) -> Vec<(&[u8], &[u8])> {
    trx.calls
        .iter()
        .filter(|call| call.call_type == CallType::Create && !call.state_reverted && !call.status_failed)
        .map(|call| (call.address.as_slice(), call.caller.as_slice()))
        .collect()
}

fn verify(entry: &PoolEntry, source: &Source, trx: &TransactionTrace, creations: &[(&[u8], &[u8])], verification: &Verification) -> Result<(), Reason> {
    let log = match source {
        // `collect_curvefi_init` keys the transaction's own root CREATE.
        Source::Deployment => return Ok(()),
        Source::Log(log) => *log,
    };
    if let Some(event) = Initialize::match_and_decode(log) {
        if !contains(&verification.uniswap_v4_pool_managers, &log.address) {
            return Err(Reason::ForeignPoolManager);
        }
        if pool_id(&event) != Some(event.id) {
            return Err(Reason::PoolIdMismatch);
        }
        return Ok(());
    }
    if PoolRegistered::match_log(log) {
        if !contains(&verification.balancer_v3_vaults, &log.address) {
            return Err(Reason::ForeignVault);
        }
        return Ok(());
    }
    created_by_emitter(entry, log, trx, creations, verification)
}

fn created_by_emitter(entry: &PoolEntry, log: &Log, trx: &TransactionTrace, creations: &[(&[u8], &[u8])], verification: &Verification) -> Result<(), Reason> {
    if trx.calls.is_empty() {
        return Err(Reason::NoCallTraces);
    }
    let emitter = <[u8; 20]>::try_from(log.address.as_slice()).ok();
    let created = creations.iter().any(|(address, caller)| {
        *address == entry.address.as_slice()
            && (*caller == log.address.as_slice()
                || match (emitter, <[u8; 20]>::try_from(*caller)) {
                    (Some(factory), Ok(deployer)) => verification.deployers.contains(&(factory, deployer)),
                    _ => false,
                })
    });
    if created {
        Ok(())
    } else {
        Err(Reason::NotCreatedByEmitter)
    }
}

fn contains(set: &BTreeSet<[u8; 20]>, address: &[u8]) -> bool {
    <[u8; 20]>::try_from(address).is_ok_and(|address| set.contains(&address))
}

/// `keccak256(abi.encode(PoolKey))` of the event's key: five words, the
/// addresses left-padded, `fee` (uint24) zero-extended and `tickSpacing`
/// (int24) sign-extended. `None` when a field does not fit its type.
pub(crate) fn pool_id(event: &Initialize) -> Option<[u8; 32]> {
    let fee = {
        let bytes = event.fee.to_signed_bytes_be();
        if bytes.first().is_some_and(|byte| byte & 0x80 != 0) {
            return None;
        }
        let significant = &bytes[bytes.iter().take_while(|byte| **byte == 0).count()..];
        if significant.len() > 3 {
            return None;
        }
        left_padded(significant, 0)?
    };
    let tick_spacing = {
        let bytes = event.tick_spacing.to_signed_bytes_be();
        if bytes.len() > 3 {
            return None;
        }
        let fill = if bytes.first().is_some_and(|byte| byte & 0x80 != 0) { 0xff } else { 0 };
        left_padded(&bytes, fill)?
    };
    let mut hasher = Keccak::v256();
    for word in [
        left_padded(&event.currency0, 0)?,
        left_padded(&event.currency1, 0)?,
        fee,
        tick_spacing,
        left_padded(&event.hooks, 0)?,
    ] {
        hasher.update(&word);
    }
    let mut id = [0u8; 32];
    hasher.finalize(&mut id);
    Some(id)
}

fn left_padded(value: &[u8], fill: u8) -> Option<[u8; 32]> {
    let start = 32usize.checked_sub(value.len())?;
    let mut word = [fill; 32];
    word[start..].copy_from_slice(value);
    Some(word)
}
