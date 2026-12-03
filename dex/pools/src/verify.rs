//! Pool creations a store can trust: [`project_verified`] keeps an entry only
//! when the block itself proves it.
//!
//! [`project`](crate::project) records every matching creation event, from any
//! contract, and the first writer of a key wins. Uniswap V2/V3 pair addresses
//! (CREATE2) and V4 pool ids are predictable, so a contract can emit a creation
//! event for a pool that does not exist yet, naming other tokens, and a store
//! that keeps the first value would keep it forever. `project_verified` drops
//! such an entry before the first-writer rule applies, so the real creation
//! still wins. Every tightening lives here: `project`, `store_pools` and
//! `map_pools` keep v0.8.0's output.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use substreams::errors::Error;
use substreams::Hex;
use substreams_abis::dex::{
    balancer::v3::vault::events::PoolRegistered,
    curvefi::{
        cryptoswapfactory::events::CryptoPoolDeployed,
        factory::events::{MetaPoolDeployed, PlainPoolDeployed},
    },
    uniswap::v4::poolmanager::events::Initialize,
};
use substreams_ethereum::pb::eth::v2::{Block, Call, CallType, Log, TransactionTrace};
use substreams_ethereum::Event;
use tiny_keccak::{Hasher, Keccak};

use crate::{collect_log, curvefi, Pool, PoolCreated, PoolEntry, Pools};

/// The per-chain contracts [`project_verified`] trusts. Addresses are 20 bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verification {
    /// Uniswap V4 PoolManagers whose `Initialize` logs are kept.
    pub uniswap_v4_pool_managers: BTreeSet<[u8; 20]>,
    /// Balancer V3 Vaults whose `PoolRegistered` logs are kept.
    pub balancer_v3_vaults: BTreeSet<[u8; 20]>,
    /// `(factory, deployer)` pairs for factories that create their pools through
    /// a separate deployer contract, such as PancakeSwap V3: a pool the
    /// deployer created, in a call the factory made from the call that logged
    /// the creation, counts as created by the factory.
    pub deployers: BTreeSet<([u8; 20], [u8; 20])>,
}

/// Entries [`project_verified`] dropped, by reason, before the first-writer
/// rule: a dropped entry is counted even when a verified entry already holds
/// its key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dropped {
    /// A pool that is a contract, which the call that logged its creation did
    /// not create (itself, or through a configured deployer).
    pub not_created_by_emitter: u64,
    /// A Curve factory event whose call created no single candidate pool:
    /// none, or several.
    pub ambiguous_creation: u64,
    /// A pool that is a contract, in a transaction without call traces, where
    /// its creation cannot be checked.
    pub no_call_traces: u64,
    /// A Curve pool read from a deployment's constructor arguments, which no
    /// block can prove (see [`project_verified`]).
    pub curve_constructor: u64,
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
        self.not_created_by_emitter
            + self.ambiguous_creation
            + self.no_call_traces
            + self.curve_constructor
            + self.foreign_pool_manager
            + self.pool_id_mismatch
            + self.foreign_vault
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
/// of each pool.
///
/// An entry is kept when:
///
/// - **its pool is a contract** (Uniswap V1/V2/V3, Kyber Elastic, Aerodrome,
///   TraderJoe, Bancor, SunPump): a successful CREATE or CREATE2 call created
///   the event's pool, as a direct child of the call that emitted the event,
///   with the emitter as its caller; or, for a deployer configured in
///   [`Verification::deployers`], the deployer created it in a call the
///   emitter made from that same call. A transaction without call traces
///   proves nothing, so these entries are dropped there;
/// - **it is a Curve factory event** (`PlainPoolDeployed`, `MetaPoolDeployed`,
///   `CryptoPoolDeployed`), which names no pool: the pool is the one contract
///   the emitting call created itself, other than a `CryptoPoolDeployed`'s LP
///   token. `project` keys these events by the transaction's first CREATE
///   instead, which a re-entrant coin or the crypto factory's LP token can
///   make another contract;
/// - **it is a Uniswap V4 `Initialize`**: the emitter is a configured
///   PoolManager, and the pool id equals
///   `keccak256(abi.encode(currency0, currency1, fee, tickSpacing, hooks))` of
///   the event's own fields;
/// - **it is a Balancer V3 `PoolRegistered`**: the emitter is a configured
///   Vault.
///
/// Curve pools read from a deployment's constructor arguments are never kept:
/// the parser reads the last eight words of any deployment as 3pool's
/// constructor, and 14 of Curve's direct pools (its metapools) share that
/// layout's types with other meanings, so no check on the arguments alone
/// tells a correct entry from a wrong one.
///
/// When every entry verifies and no Curve event is re-keyed, the pools equal
/// `project`'s.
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
        if curvefi::collect_curvefi_init(trx).is_some_and(|entry| !entry.address.is_empty()) {
            dropped.curve_constructor += 1;
        }
        // Built on the transaction's first creation log, if any.
        let creates = OnceCell::new();
        for (log, call) in logs_with_calls(trx)? {
            let entry = match verify_log(log, call, trx, &creates, verification) {
                Ok(Some(entry)) => entry,
                Ok(None) => continue,
                Err(reason) => {
                    reason.count(&mut dropped);
                    continue;
                }
            };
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
    AmbiguousCreation,
    NoCallTraces,
    ForeignPoolManager,
    PoolIdMismatch,
    ForeignVault,
}

impl Reason {
    fn count(self, dropped: &mut Dropped) {
        let counter = match self {
            Self::NotCreatedByEmitter => &mut dropped.not_created_by_emitter,
            Self::AmbiguousCreation => &mut dropped.ambiguous_creation,
            Self::NoCallTraces => &mut dropped.no_call_traces,
            Self::ForeignPoolManager => &mut dropped.foreign_pool_manager,
            Self::PoolIdMismatch => &mut dropped.pool_id_mismatch,
            Self::ForeignVault => &mut dropped.foreign_vault,
        };
        *counter += 1;
    }
}

/// `trx_logs`'s logs, in the same order, each with the call that emitted it;
/// `None` for receipt logs, when the transaction has no call traces.
fn logs_with_calls(trx: &TransactionTrace) -> Result<Vec<(&Log, Option<&Call>)>, Error> {
    if trx.calls.is_empty() {
        let receipt = trx
            .receipt
            .as_option()
            .ok_or_else(|| Error::msg("successful transaction has neither call traces nor a receipt"))?;
        Ok(receipt.logs.iter().map(|log| (log, None)).collect())
    } else {
        Ok(trx.logs_with_calls().map(|(log, view)| (log, Some(view.call))).collect())
    }
}

/// A transaction's successful CREATEs, indexed once so that each creation log
/// costs lookups rather than a scan of every call: forged creation logs then
/// cost linear time in the transaction's calls and logs, not their product.
struct Creates<'a> {
    /// Successful CREATEs by created address, in call order.
    by_address: HashMap<&'a [u8], Vec<&'a Call>>,
    /// Non-empty addresses created by successful CREATEs, by (parent call
    /// index, caller), in call order.
    by_parent: HashMap<(u32, &'a [u8]), Vec<&'a [u8]>>,
    /// Every call by index (a list, should two calls share one).
    calls: HashMap<u32, Vec<&'a Call>>,
}

impl<'a> Creates<'a> {
    fn new(trx: &'a TransactionTrace) -> Self {
        let mut creates = Self {
            by_address: HashMap::new(),
            by_parent: HashMap::new(),
            calls: HashMap::with_capacity(trx.calls.len()),
        };
        for call in &trx.calls {
            creates.calls.entry(call.index).or_default().push(call);
            if successful_create(call) {
                creates.by_address.entry(call.address.as_slice()).or_default().push(call);
                if !call.address.is_empty() {
                    creates
                        .by_parent
                        .entry((call.parent_index, call.caller.as_slice()))
                        .or_default()
                        .push(call.address.as_slice());
                }
            }
        }
        creates
    }
}

/// The verified entry of one log, `None` when the log creates no pool.
fn verify_log<'a>(
    log: &Log,
    call: Option<&Call>,
    trx: &'a TransactionTrace,
    creates: &OnceCell<Creates<'a>>,
    verification: &Verification,
) -> Result<Option<PoolEntry>, Reason> {
    if let Some(event) = Initialize::match_and_decode(log) {
        if !contains(&verification.uniswap_v4_pool_managers, &log.address) {
            return Err(Reason::ForeignPoolManager);
        }
        if pool_id(&event) != Some(event.id) {
            return Err(Reason::PoolIdMismatch);
        }
        return Ok(collect_log(log, None));
    }
    if PoolRegistered::match_log(log) {
        let Some(entry) = collect_log(log, None) else {
            return Ok(None);
        };
        if !contains(&verification.balancer_v3_vaults, &log.address) {
            return Err(Reason::ForeignVault);
        }
        return Ok(Some(entry));
    }
    if let Some(lp_token) = curve_factory_event(log) {
        let call = call.ok_or(Reason::NoCallTraces)?;
        let pool = curve_pool(log, call, creates.get_or_init(|| Creates::new(trx)), lp_token.as_deref())?;
        return Ok(collect_log(log, Some(&pool)));
    }
    let Some(entry) = collect_log(log, None) else {
        return Ok(None);
    };
    if entry.address.is_empty() {
        return Ok(None);
    }
    let call = call.ok_or(Reason::NoCallTraces)?;
    created_by_call(&entry.address, log, call, creates.get_or_init(|| Creates::new(trx)), verification)?;
    Ok(Some(entry))
}

/// For a Curve factory event that decodes: `Some(None)`, or for
/// `CryptoPoolDeployed` `Some(Some(lp_token))`.
fn curve_factory_event(log: &Log) -> Option<Option<Vec<u8>>> {
    if PlainPoolDeployed::match_and_decode(log).is_some() || MetaPoolDeployed::match_and_decode(log).is_some() {
        return Some(None);
    }
    CryptoPoolDeployed::match_and_decode(log).map(|event| Some(event.token))
}

/// Whether `call` is a successful CREATE or CREATE2.
fn successful_create(call: &Call) -> bool {
    call.call_type == CallType::Create && !call.state_reverted && !call.status_failed
}

/// The one contract the emitting call created itself, other than `lp_token`.
fn curve_pool(log: &Log, call: &Call, creates: &Creates, lp_token: Option<&[u8]>) -> Result<Vec<u8>, Reason> {
    let mut created = creates
        .by_parent
        .get(&(call.index, log.address.as_slice()))
        .into_iter()
        .flatten()
        .copied()
        .filter(|address| Some(*address) != lp_token);
    match (created.next(), created.next()) {
        (Some(pool), None) => Ok(pool.to_vec()),
        _ => Err(Reason::AmbiguousCreation),
    }
}

/// `pool` was created by a direct child CREATE of the emitting call, with the
/// emitter as caller, or by a configured deployer that the emitter called from
/// the emitting call.
fn created_by_call(pool: &[u8], log: &Log, call: &Call, creates: &Creates, verification: &Verification) -> Result<(), Reason> {
    let emitter = <[u8; 20]>::try_from(log.address.as_slice()).ok();
    let created = creates.by_address.get(pool).into_iter().flatten().any(|create| {
        if create.parent_index == call.index && create.caller == log.address {
            return true;
        }
        let (Some(factory), Ok(deployer)) = (emitter, <[u8; 20]>::try_from(create.caller.as_slice())) else {
            return false;
        };
        verification.deployers.contains(&(factory, deployer))
            && creates
                .calls
                .get(&create.parent_index)
                .into_iter()
                .flatten()
                .any(|parent| parent.parent_index == call.index && parent.caller == log.address && parent.address == create.caller)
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
