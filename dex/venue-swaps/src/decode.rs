//! Apply venue and direction rules to strictly decoded shared ABI events.

use substreams::scalar::BigInt;
use substreams_abis::dex::erc4626_hook::erc4626hook::events::HookSwap;
use substreams_abis::dex::eulerswap::v1::eulerswap::events::Swap as EulerSwap;
use substreams_abis::dex::pancakeswap::v3 as pancake;
use substreams_abis::dex::uniswap::{v2, v3, v4};
use substreams_abis::dex::velodrome::slipstream::clfactory::events::PoolCreated as SlipstreamCreated;
use substreams_abis::standard::erc20::events::Transfer;
use substreams_ethereum::abi;
use tiny_keccak::{Hasher, Keccak};

use crate::unichain::{self, Hook, DYOR_FACTORY, DYOR_START, MANAGER};
use crate::{Log, Network, Pool, Venue};

pub fn ordered(a: &[u8], b: &[u8]) -> bool {
    a.len() == 20 && b.len() == 20 && a != [0; 20] && a < b
}

// The manager commits to these five fields as keccak256(abi.encode(PoolKey)).
fn pool_id(event: &v4::poolmanager::events::Initialize) -> [u8; 32] {
    let mut key = Vec::with_capacity(5 * 32);
    abi::write_address(&mut key, &event.currency0);
    abi::write_address(&mut key, &event.currency1);
    abi::write_uint(&mut key, &event.fee);
    abi::write_int(&mut key, &event.tick_spacing);
    abi::write_address(&mut key, &event.hooks);
    let mut hash = Keccak::v256();
    hash.update(&key);
    let mut id = [0; 32];
    hash.finalize(&mut id);
    id
}

pub fn creation(network: Network, number: u64, log: &Log, earlier: &[Log]) -> Option<(Vec<u8>, Pool)> {
    let (key, a, b) = if network.pancake_v3(number, &log.address) {
        let event = pancake::factory::events::PoolCreated::match_and_decode_strict(log)?;
        if event.fee >= 1_000_000 || !(1..16_384).contains(&event.tick_spacing) {
            return None;
        }
        (event.pool, event.token0, event.token1)
    } else if network.slipstream(number, &log.address).is_some() {
        let event = SlipstreamCreated::match_and_decode_strict(log)?;
        if !(1..16_384).contains(&event.tick_spacing) {
            return None;
        }
        (event.pool, event.token0, event.token1)
    } else if network == Network::Unichain && log.address == DYOR_FACTORY && number >= DYOR_START {
        let event = v2::factory::events::PairCreated::match_and_decode_strict(log)?;
        (event.pair, event.token0, event.token1)
    } else if network == Network::Unichain && log.address == MANAGER {
        let event = v4::poolmanager::events::Initialize::match_and_decode_strict(log)?;
        let hook = unichain::hook(number, &event.id)?;
        if event.hooks != hook.address || pool_id(&event) != hook.pool {
            return None;
        }
        (event.id.to_vec(), event.currency0, event.currency1)
    } else if network == Network::Ethereum {
        return crate::ethereum::creation(number, log, earlier);
    } else {
        return None;
    };
    if key == [0; 20] || !ordered(&a, &b) {
        return None;
    }
    Some((
        key,
        Pool {
            tokens: vec![a, b],
            factory: log.address.clone(),
        },
    ))
}

pub struct Amounts {
    pub zero_in: bool,
    pub input: String,
    pub output: String,
}

pub fn signed(a: BigInt, b: BigInt) -> Option<Amounts> {
    let (zero_in, input, output) = match (a > 0 && b < 0, b > 0 && a < 0) {
        (true, false) => (true, a, b.absolute()),
        (false, true) => (false, b, a.absolute()),
        _ => return None,
    };
    Some(Amounts {
        zero_in,
        input: input.to_string(),
        output: output.to_string(),
    })
}

fn unsigned(in0: BigInt, in1: BigInt, out0: BigInt, out1: BigInt) -> Option<Amounts> {
    let (zero_in, input, output) = match (in0.is_zero(), in1.is_zero(), out0.is_zero(), out1.is_zero()) {
        (false, true, true, false) => (true, in0, out1),
        (true, false, false, true) => (false, in1, out0),
        _ => return None,
    };
    Some(Amounts {
        zero_in,
        input: input.to_string(),
        output: output.to_string(),
    })
}

pub fn pancake_v3(log: &Log) -> Option<Amounts> {
    let event = pancake::pool::events::Swap::match_and_decode_strict(log)?;
    // The signed deltas already describe the trade. Protocol fees are metadata.
    signed(event.amount0, event.amount1)
}

pub fn slipstream(log: &Log) -> Option<Amounts> {
    let event = v3::pool::events::Swap::match_and_decode_strict(log)?;
    signed(event.amount0, event.amount1)
}

pub fn dyorswap(log: &Log) -> Option<Amounts> {
    let event = v2::pair::events::Swap::match_and_decode_strict(log)?;
    unsigned(event.amount0_in, event.amount1_in, event.amount0_out, event.amount1_out)
}

pub fn hook_amounts(hook: &Hook, earlier: &[Log], anchor_index: u32, sender: &[u8], pool: &Pool) -> Option<Amounts> {
    let (log, before_hook) = earlier.split_last()?;
    if log.address != hook.address || log.block_index.checked_add(1) != Some(anchor_index) {
        return None;
    }
    match hook.venue {
        Venue::Eulerswap => {
            let event = EulerSwap::match_and_decode_strict(log)?;
            if event.sender != sender || event.to != MANAGER {
                return None;
            }
            // Use the net swap reported by the hook. Reserves are not trade amounts.
            unsigned(event.amount0_in, event.amount1_in, event.amount0_out, event.amount1_out)
        }
        Venue::Erc4626Hook => {
            let event = HookSwap::match_and_decode_strict(log)?;
            if event.pool_id != hook.pool || event.sender != sender {
                return None;
            }
            erc4626_amounts(event, hook, before_hook, pool)
        }
        _ => None,
    }
}

// The reviewed hook reverses both signs on exact-output swaps. PoolManager
// transfers the input asset to the hook in both modes. Stop at the previous
// call to this hook so consecutive swaps never share transfer evidence.
fn erc4626_amounts(event: HookSwap, hook: &Hook, before_hook: &[Log], pool: &Pool) -> Option<Amounts> {
    let [token0, token1] = pool.tokens.as_slice() else {
        return None;
    };
    let mut inputs = before_hook
        .iter()
        .rev()
        .take_while(|log| log.address != hook.address || !HookSwap::match_log(*log))
        .filter(|log| log.address == *token0 || log.address == *token1)
        .filter_map(|log| {
            let transfer = Transfer::match_and_decode_strict(log)?;
            (transfer.from == MANAGER && transfer.to == hook.address).then_some((log.address == *token0, transfer.value))
        });
    let (zero_in, value) = inputs.next()?;
    let input = if zero_in { &event.amount0 } else { &event.amount1 };
    if inputs.next().is_some() || input.absolute() != value {
        return None;
    }
    if *input < 0 {
        signed(-event.amount0, -event.amount1)
    } else {
        signed(event.amount0, event.amount1)
    }
}
