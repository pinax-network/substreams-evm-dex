//! Signature dispatch and canonical ABI checks for the reviewed events.

use substreams::{hex, scalar::BigInt};
use substreams_abis::dex::pancakeswap::v3 as pancake;
use substreams_abis::dex::uniswap::{v2, v3, v4};
use substreams_ethereum::{abi, Event};
use tiny_keccak::{Hasher, Keccak};

use crate::unichain::{self, Hook, DYOR_FACTORY, DYOR_START, MANAGER};
use crate::{Log, Network, Pool, Venue};

// These three events have no generated decoder in substreams-abis v2.0.0.
// The tests recompute each constant from the event signature.
const SLIPSTREAM_CREATED: [u8; 32] = hex!("ab0d57f0df537bb25e80245ef7748fa62353808c54d6e528a9dd20887aed9ac2");
const EULER_SWAP: [u8; 32] = hex!("4813b0ad1586a6c47f088a07b488c1eadc58e7e7a9c3f1a71b3f33c5379133aa");
const HOOK_SWAP: [u8; 32] = hex!("365f10e9e7ce45d7acfd986c42e0b666f8af282e440e6dafc78c1f2b2f786760");

pub fn ordered(a: &[u8], b: &[u8]) -> bool {
    a.len() == 20 && b.len() == 20 && a != [0; 20] && a < b
}

fn padded_address(word: &[u8]) -> Option<&[u8]> {
    (word.len() == 32 && word[..12] == [0; 12]).then(|| &word[12..])
}

// Solidity sign-extends intN to 32 bytes. The ABI reader alone accepts
// out-of-range values and noncanonical address padding.
fn signed_word(word: &[u8], bytes: usize) -> bool {
    let padding = if word[32 - bytes] & 0x80 == 0 { 0 } else { 0xff };
    word[..32 - bytes].iter().all(|b| *b == padding)
}

// Both factories bound enabled int24 tick spacings to 1..16_384.
fn valid_spacing(word: &[u8]) -> bool {
    word.len() == 32 && word[..30] == [0; 30] && (1..16_384).contains(&u16::from_be_bytes([word[30], word[31]]))
}

pub fn creation(network: Network, number: u64, log: &Log) -> Option<(Vec<u8>, Pool)> {
    let (key, a, b) = if network.pancake_v3(number, &log.address) {
        let event = pancake::factory::events::PoolCreated::match_and_decode(log)?;
        padded_address(&log.topics[1])?;
        padded_address(&log.topics[2])?;
        padded_address(&log.data[32..])?;
        if log.topics[3].len() != 32 || event.fee >= 1_000_000 || !valid_spacing(&log.data[..32]) {
            return None;
        }
        (event.pool, event.token0, event.token1)
    } else if network.slipstream(number, &log.address).is_some() {
        let [topic, token0, token1, spacing] = log.topics.as_slice() else {
            return None;
        };
        if *topic != SLIPSTREAM_CREATED || !valid_spacing(spacing) {
            return None;
        }
        (
            padded_address(&log.data)?.to_vec(),
            padded_address(token0)?.to_vec(),
            padded_address(token1)?.to_vec(),
        )
    } else if network == Network::Unichain && log.address == DYOR_FACTORY && number >= DYOR_START {
        let event = v2::factory::events::PairCreated::match_and_decode(log)?;
        padded_address(&log.topics[1])?;
        padded_address(&log.topics[2])?;
        padded_address(&log.data[..32])?;
        (event.pair, event.token0, event.token1)
    } else if network == Network::Unichain && log.address == MANAGER {
        let event = v4::poolmanager::events::Initialize::match_and_decode(log)?;
        let hook = unichain::hook(number, &event.id)?;
        if event.hooks != hook.address || log.topics[1].len() != 32 || log.data[96..108] != [0; 12] || !signed_word(&log.data[128..160], 3) {
            return None;
        }
        padded_address(&log.topics[2])?;
        padded_address(&log.topics[3])?;
        // PoolId = keccak256(abi.encode(currency0,currency1,fee,tickSpacing,hooks)).
        // The indexed currencies and first three words are already ABI padded.
        let mut hash = Keccak::v256();
        hash.update(&log.topics[2]);
        hash.update(&log.topics[3]);
        hash.update(&log.data[..96]);
        let mut id = [0; 32];
        hash.finalize(&mut id);
        if id != hook.pool {
            return None;
        }
        (id.to_vec(), event.currency0, event.currency1)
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

fn signed(a: BigInt, b: BigInt) -> Option<Amounts> {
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

// V3 and V4 Swap end with the same price, liquidity and signed tick.
// The V4 event also includes a final uint24 fee.
fn canonical_state(data: &[u8]) -> bool {
    data[64..76] == [0; 12] && data[96..112] == [0; 16] && signed_word(&data[128..160], 3)
}

pub fn pancake_v3(log: &Log) -> Option<Amounts> {
    let event = pancake::pool::events::Swap::match_and_decode(log)?;
    padded_address(&log.topics[1])?;
    padded_address(&log.topics[2])?;
    // The two final uint128 protocol fees are metadata in the raw log.
    // The signed amount deltas already describe the trade.
    if !canonical_state(&log.data) || log.data[160..176] != [0; 16] || log.data[192..208] != [0; 16] {
        return None;
    }
    signed(event.amount0, event.amount1)
}

pub fn slipstream(log: &Log) -> Option<Amounts> {
    let event = v3::pool::events::Swap::match_and_decode(log)?;
    padded_address(&log.topics[1])?;
    padded_address(&log.topics[2])?;
    if !canonical_state(&log.data) {
        return None;
    }
    signed(event.amount0, event.amount1)
}

pub fn dyorswap(log: &Log) -> Option<Amounts> {
    let event = v2::pair::events::Swap::match_and_decode(log)?;
    padded_address(&log.topics[1])?;
    padded_address(&log.topics[2])?;
    unsigned(event.amount0_in, event.amount1_in, event.amount0_out, event.amount1_out)
}

pub fn hook_amounts(hook: &Hook, log: &Log, anchor: &Log) -> Option<Amounts> {
    let [topic, first, second] = log.topics.as_slice() else {
        return None;
    };
    if log.address != hook.address || log.block_index.checked_add(1) != Some(anchor.block_index) || anchor.topics[1] != hook.pool {
        return None;
    }
    if !canonical_state(&anchor.data) || anchor.data[160..189] != [0; 29] {
        return None;
    }
    let sender = padded_address(&anchor.topics[2])?;
    let data = &log.data;
    match hook.venue {
        Venue::Eulerswap if *topic == EULER_SWAP && data.len() == 192 => {
            // Indexed sender and recipient. The two uint112 reserves are not
            // trade amounts. Use the net swap reported by the hook.
            if padded_address(first)? != sender || padded_address(second)? != MANAGER || data[128..146] != [0; 18] || data[160..178] != [0; 18] {
                return None;
            }
            unsigned(
                abi::read_uint(data, 0, "amount0In").ok()?,
                abi::read_uint(data, 32, "amount1In").ok()?,
                abi::read_uint(data, 64, "amount0Out").ok()?,
                abi::read_uint(data, 96, "amount1Out").ok()?,
            )
        }
        Venue::Erc4626Hook if *topic == HOOK_SWAP && data.len() == 128 => {
            if *first != hook.pool || padded_address(second)? != sender || data[64..80] != [0; 16] || data[96..112] != [0; 16] {
                return None;
            }
            if !signed_word(&data[..32], 16) || !signed_word(&data[32..64], 16) {
                return None;
            }
            // HookSwap signs are from the pool's perspective, positive in.
            signed(abi::read_int(data, 0, "amount0").ok()?, abi::read_int(data, 32, "amount1").ok()?)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures() {
        for (signature, expected) in [
            ("PoolCreated(address,address,int24,address)", SLIPSTREAM_CREATED),
            ("Swap(address,uint256,uint256,uint256,uint256,uint112,uint112,address)", EULER_SWAP),
            ("HookSwap(bytes32,address,int128,int128,uint128,uint128)", HOOK_SWAP),
        ] {
            let mut hash = Keccak::v256();
            hash.update(signature.as_bytes());
            let mut actual = [0; 32];
            hash.finalize(&mut actual);
            assert_eq!(actual, expected, "{signature}");
        }
    }
}
