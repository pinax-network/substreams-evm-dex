//! Approved factory and vault deployments with venue-specific execution rules.
//! Store the contract's asset order. Sorting breaks index-based trades.

use std::collections::BTreeSet;

use substreams::{hex, scalar::BigInt};
use substreams_abis::dex::{
    algebra,
    balancer::{v1 as balancer_v1, v2::vault::events as vault},
    curvefi,
    dodo::v2 as dodo,
    fluid,
    maverick::v2 as maverick,
    metric, propamm, velodrome,
};

use crate::{
    decode::{self, Amounts},
    pb, unichain, Log, Network, Pool, Venue,
};

const SUPERNOVA: [u8; 20] = hex!("44b7fbd4d87149efa5347c451e74b9fd18e89c55");
const ALGEBRA: [u8; 20] = hex!("fb8ed3485efa29a0e4bed93351dd51b59fc4b0f0");
const METRIC: [u8; 20] = hex!("2a53833cc95548cf52c7b159110e22d3a9018f32");
const TRICRYPTO: [u8; 20] = hex!("0c0e5f2ff0ff18a3be9b835635039256dc4b4963");
const TWOCRYPTO: [u8; 20] = hex!("98ee851a00abee0d95d08cf4ca2bdce32aeaaf7f");
const BFACTORY: [u8; 20] = hex!("9424b1412450d0f8fc2255faf6046b98213b76bd");
const VAULT: [u8; 20] = hex!("ba12222222228d8ba445958a75a0704d566bf2c8");
const FLUID: [u8; 20] = hex!("91716c4eda1fb55e84bf8b4c7085f84285c19085");
const DPP: [u8; 20] = hex!("5336ede8f971339f6c0e304c66ba16f1296a2fbe");
const DSP: [u8; 20] = hex!("6fddb76c93299d985f4d3fc7ac468f9a168577a4");
const DVM: [u8; 20] = hex!("72d220ce168c4f361dd4dee5d826a01ad8598f6c");
const MAVERICK: [u8; 20] = hex!("0a7e848aca42d879ef06507fca0e7b33a0a63c1e");
const GOLIATH: [u8; 20] = hex!("4367985a63063fc970b009c6e599e9225181f551");

// Each customPoolByPair result depends on the deployer as well as the pair.
const CUSTOM_DEPLOYERS: &[[u8; 20]] = &[
    hex!("42f5ecd6497d42e093de05bec73e33ceb82493da"),
    hex!("1c798614ef4c6a8f8a1aab25785714933e59e963"),
    hex!("c815b4e0abae3155f8f4f9e404f17c9fa6928eb8"),
    hex!("44acd9579650d300ebbeac2e483b97fdcacdddc0"),
];

pub fn deployment(network: Network, number: u64, factory: &[u8]) -> Option<Venue> {
    match network {
        Network::Unichain => {
            return match <[u8; 20]>::try_from(factory).ok()? {
                unichain::TWOCRYPTO_FACTORY if number >= unichain::TWOCRYPTO_START => Some(Venue::CurveCryptoNg),
                unichain::TRICRYPTO_FACTORY if number >= unichain::TRICRYPTO_START => Some(Venue::CurveCryptoNg),
                unichain::CLASSIC_FACTORY if number >= unichain::CLASSIC_START => Some(Venue::VelodromeClassic),
                _ => None,
            };
        }
        Network::Ethereum => (),
        Network::Base | Network::Bsc => return None,
    }
    let (start, venue) = match <[u8; 20]>::try_from(factory).ok()? {
        SUPERNOVA => (24_390_427, Venue::SupernovaAlgebra),
        ALGEBRA => (23_739_977, Venue::Algebra),
        METRIC => (25_984_373, Venue::Metric),
        TRICRYPTO => (17_371_439, Venue::CurveCryptoNg),
        TWOCRYPTO => (18_867_338, Venue::CurveCryptoNg),
        BFACTORY => (9_562_480, Venue::BalancerV1),
        VAULT => (12_272_146, Venue::BalancerV2),
        FLUID => (21_015_648, Venue::Fluid),
        DPP => (13_397_058, Venue::DodoV2),
        DSP => (12_269_078, Venue::DodoV2),
        DVM => (11_704_651, Venue::DodoV2),
        MAVERICK => (20_027_237, Venue::MaverickV2),
        _ => return None,
    };
    (number >= start).then_some(venue)
}

fn address(value: &[u8]) -> bool {
    value.len() == 20 && value != [0; 20]
}

fn valid_tokens(tokens: &[Vec<u8>]) -> bool {
    let mut seen = BTreeSet::new();
    tokens.iter().all(|token| address(token) && seen.insert(token))
}

pub fn creation(network: Network, number: u64, log: &Log, earlier: &[Log]) -> Option<(Vec<u8>, Pool)> {
    let venue = deployment(network, number, &log.address)?;
    let (key, tokens) = match venue {
        Venue::SupernovaAlgebra => {
            let e = algebra::factory::events::CustomPool::match_and_decode_strict(log)?;
            if !CUSTOM_DEPLOYERS.iter().any(|d| e.deployer == *d) || !decode::ordered(&e.token0, &e.token1) {
                return None;
            }
            (e.pool, vec![e.token0, e.token1])
        }
        Venue::Algebra => {
            let e = algebra::factory::events::Pool::match_and_decode_strict(log)?;
            if !decode::ordered(&e.token0, &e.token1) {
                return None;
            }
            (e.pool, vec![e.token0, e.token1])
        }
        Venue::Metric => {
            let e = metric::factory::events::PoolCreated::match_and_decode_strict(log)?;
            if e.factory != log.address {
                return None;
            }
            (e.pool_address, vec![e.token0, e.token1])
        }
        Venue::VelodromeClassic => {
            let e = velodrome::poolfactory::events::PoolCreated::match_and_decode_strict(log)?;
            if !decode::ordered(&e.token0, &e.token1) {
                return None;
            }
            // Stable and volatile pools for the same pair have separate addresses.
            (e.pool, vec![e.token0, e.token1])
        }
        Venue::CurveCryptoNg if log.address == TRICRYPTO || log.address == unichain::TRICRYPTO_FACTORY => {
            let e = curvefi::tricryptofactory::events::TricryptoPoolDeployed::match_and_decode_strict(log)?;
            (e.pool, Vec::from(e.coins))
        }
        Venue::CurveCryptoNg => {
            let e = curvefi::twocryptofactory::events::TwocryptoPoolDeployed::match_and_decode_strict(log)?;
            (e.pool, Vec::from(e.coins))
        }
        Venue::BalancerV1 => {
            // A BPool binds tokens after creation and can change them. Only
            // membership is immutable. LOG_SWAP supplies both traded assets.
            let e = balancer_v1::bfactory::events::LogNewPool::match_and_decode_strict(log)?;
            (e.pool, vec![])
        }
        Venue::BalancerV2 => vault_registration(log, earlier)?,
        Venue::Fluid => {
            let e = fluid::factory::events::DexT1Deployed::match_and_decode_strict(log)?;
            (e.dex, vec![e.supply_token, e.borrow_token])
        }
        Venue::DodoV2 if log.address == DPP => {
            let e = dodo::dppfactory::events::NewDpp::match_and_decode_strict(log)?;
            (e.dpp, vec![e.base_token, e.quote_token])
        }
        Venue::DodoV2 if log.address == DSP => {
            let e = dodo::dspfactory::events::NewDsp::match_and_decode_strict(log)?;
            (e.dsp, vec![e.base_token, e.quote_token])
        }
        Venue::DodoV2 => {
            let e = dodo::dvmfactory::events::NewDvm::match_and_decode_strict(log)?;
            (e.dvm, vec![e.base_token, e.quote_token])
        }
        Venue::MaverickV2 => {
            let e = maverick::factory::events::PoolCreated::match_and_decode_strict(log)?;
            (e.pool_address, vec![e.token_a, e.token_b])
        }
        _ => return None,
    };
    if (venue != Venue::BalancerV2 && !address(&key)) || !valid_tokens(&tokens) {
        return None;
    }
    Some((
        key,
        Pool {
            factory: log.address.clone(),
            tokens,
        },
    ))
}

fn vault_registration(log: &Log, earlier: &[Log]) -> Option<(Vec<u8>, Vec<Vec<u8>>)> {
    let e = vault::TokensRegistered::match_and_decode_strict(log)?;
    if e.tokens.len() < 2 || e.asset_managers.len() != e.tokens.len() {
        return None;
    }
    // Require the Vault's registration earlier in this very receipt. A later
    // change to a mutable pool's asset set must never create a registry entry.
    let registration = earlier
        .iter()
        .filter(|l| l.address == VAULT)
        .filter_map(vault::PoolRegistered::match_and_decode_strict)
        .find(|r| r.pool_id == e.pool_id)?;
    // The typed PoolId packs a 20-byte address, 16-bit specialization
    // and 80-bit nonce. The Vault emits the first two separately as well.
    let specialization = BigInt::from_unsigned_bytes_be(&e.pool_id[20..22]);
    if !address(&registration.pool_address)
        || !e.pool_id.starts_with(&registration.pool_address)
        || registration.specialization != specialization
        || registration.specialization > 2
        || (registration.specialization == 2 && e.tokens.len() != 2)
    {
        return None;
    }
    Some((e.pool_id.to_vec(), e.tokens))
}

struct Legs {
    input: Vec<u8>,
    output: Vec<u8>,
    amount_in: String,
    amount_out: String,
}

impl Legs {
    fn swap(self, venue: Venue, factory: Vec<u8>, pool: Vec<u8>, user: Vec<u8>) -> pb::Swap {
        pb::Swap {
            protocol: (venue as i32).into(),
            factory,
            pool,
            user,
            input_token: self.input,
            input_amount: self.amount_in,
            output_token: self.output,
            output_amount: self.amount_out,
        }
    }

    fn explicit(input: Vec<u8>, output: Vec<u8>, amount_in: BigInt, amount_out: BigInt) -> Option<Self> {
        if input == output || !address(&input) || !address(&output) || amount_in <= 0 || amount_out <= 0 {
            return None;
        }
        Some(Self {
            input,
            output,
            amount_in: amount_in.to_string(),
            amount_out: amount_out.to_string(),
        })
    }

    fn pair(tokens: &[Vec<u8>], amounts: Amounts) -> Option<Self> {
        let [a, b] = tokens else { return None };
        let (input, output) = if amounts.zero_in { (a, b) } else { (b, a) };
        Some(Self {
            input: input.clone(),
            output: output.clone(),
            amount_in: amounts.input,
            amount_out: amounts.output,
        })
    }

    fn directional(tokens: &[Vec<u8>], zero_in: bool, input: BigInt, output: BigInt) -> Option<Self> {
        if input <= 0 || output <= 0 {
            return None;
        }
        Self::pair(
            tokens,
            Amounts {
                zero_in,
                input: input.to_string(),
                output: output.to_string(),
            },
        )
    }
}

// Metric packs two signed int128 deltas in a single typed uint256. Positive
// means the pool received tokens. Never sum the per-bin fills as swaps.
fn metric_deltas(packed: BigInt) -> Option<Amounts> {
    let high = packed.clone() >> 128u32;
    let low = packed - (high.clone() << 128u32);
    let signed = |v: BigInt| if v.bits() == 128 { v - (BigInt::from(1u32) << 128u32) } else { v };
    decode::signed(signed(high), signed(low))
}

pub fn trade(network: Network, number: u64, log: &Log, user: &[u8], lookup: impl FnOnce(&[u8]) -> Option<Pool>) -> Option<pb::Swap> {
    if user.len() != 20 {
        return None;
    }
    // A route can use different vaults for the same pair. The emitter identifies
    // the venue in both address fields. ID 33 is excluded from pool volume.
    if network == Network::Ethereum && number >= 26_122_996 && log.address == GOLIATH {
        let e = propamm::ipropamm::events::Swapped::match_and_decode_strict(log)?;
        let legs = Legs::explicit(e.token_in, e.token_out, e.amount_in, e.amount_out)?;
        return Some(legs.swap(Venue::Goliath, log.address.clone(), log.address.clone(), e.sender));
    }
    let classic = network == Network::Unichain && velodrome::pool::events::Swap::match_log(log);
    // Avoid unrelated store reads on Unichain.
    if network == Network::Unichain && !classic && !curvefi::cryptoswapng::events::TokenExchange::match_log(log) {
        return None;
    }
    let vault_swap = (log.address == VAULT).then(|| vault::Swap::match_and_decode_strict(log)).flatten();
    let key = if let Some(e) = &vault_swap {
        e.pool_id.to_vec()
    } else if address(&log.address)
        && (classic
            || algebra::pool::events::Swap::match_log(log)
            || metric::pool::events::Swap::match_log(log)
            || curvefi::cryptoswapng::events::TokenExchange::match_log(log)
            || balancer_v1::bpool::events::LogSwap::match_log(log)
            || fluid::dex::events::Swap::match_log(log)
            || dodo::pool::events::DodoSwap::match_log(log)
            || maverick::pool::events::PoolSwap::match_log(log))
    {
        log.address.clone()
    } else {
        return None;
    };
    let pool = lookup(&key)?;
    let venue = deployment(network, number, &pool.factory)?;
    let tokens = &pool.tokens;
    if !valid_tokens(tokens) {
        return None;
    }
    let mut event_user = None;
    let legs = match venue {
        Venue::VelodromeClassic => {
            let e = velodrome::pool::events::Swap::match_and_decode_strict(log)?;
            let [a, b] = tokens.as_slice() else {
                return None;
            };
            if !decode::ordered(a, b) {
                return None;
            }
            event_user = Some(e.sender);
            Legs::pair(tokens, decode::unsigned(e.amount0_in, e.amount1_in, e.amount0_out, e.amount1_out)?)?
        }
        Venue::Algebra => {
            let e = algebra::pool::events::Swap::match_and_decode_strict(log)?;
            Legs::pair(tokens, decode::signed(e.amount0, e.amount1)?)?
        }
        Venue::Metric => {
            let e = metric::pool::events::Swap::match_and_decode_strict(log)?;
            Legs::pair(tokens, metric_deltas(e.amount_deltas)?)?
        }
        Venue::CurveCryptoNg => {
            let e = curvefi::cryptoswapng::events::TokenExchange::match_and_decode_strict(log)?;
            let coin = |id: BigInt| tokens.get(usize::try_from(u64::try_from(id).ok()?).ok()?).cloned();
            Legs::explicit(coin(e.sold_id)?, coin(e.bought_id)?, e.tokens_sold, e.tokens_bought)?
        }
        Venue::BalancerV1 => {
            let e = balancer_v1::bpool::events::LogSwap::match_and_decode_strict(log)?;
            Legs::explicit(e.token_in, e.token_out, e.token_amount_in, e.token_amount_out)?
        }
        Venue::BalancerV2 => {
            let e = vault_swap?;
            Legs::explicit(e.token_in, e.token_out, e.amount_in, e.amount_out)?
        }
        Venue::Fluid => {
            let e = fluid::dex::events::Swap::match_and_decode_strict(log)?;
            Legs::directional(tokens, e.swap0to1, e.amount_in, e.amount_out)?
        }
        Venue::DodoV2 => {
            let e = dodo::pool::events::DodoSwap::match_and_decode_strict(log)?;
            Legs::explicit(e.from_token, e.to_token, e.from_amount, e.to_amount)?
        }
        Venue::MaverickV2 => {
            let e = maverick::pool::events::PoolSwap::match_and_decode_strict(log)?;
            let (_, token_a_in, _, _) = e.params;
            Legs::directional(tokens, token_a_in, e.amount_in, e.amount_out)?
        }
        _ => return None,
    };
    if venue != Venue::BalancerV1 && (!tokens.contains(&legs.input) || !tokens.contains(&legs.output)) {
        return None;
    }
    Some(legs.swap(venue, pool.factory, key, event_user.unwrap_or_else(|| user.to_vec())))
}
