//! Chain-specific permissions. No address or protocol is inherited from
//! another chain. First-code blocks also gate reads of existing state.

use substreams::hex;

use crate::{unichain, Venue};

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u64)]
pub(crate) enum Network {
    Ethereum = 1,
    Bsc = 56,
    Base = 8453,
    Unichain = 130,
}

type Factory = ([u8; 20], u64, Venue);

const ETHEREUM: &[Factory] = &[(hex!("f4fd2e6c5b60c5b365cd1b96dd6245e6d60414c2"), 26_238_245, Venue::AeroSlipstream)];
const BASE: &[Factory] = &[
    (hex!("5e7bb104d84c7cb9b682aac2f3d509f5f406809a"), 13_843_704, Venue::AerodromeSlipstream),
    (hex!("ade65c38cd4849adba595a4323a8c7ddfe89716a"), 36_953_918, Venue::AerodromeSlipstream),
    (hex!("9cb220581b91b0c83223012fe69688b92ad07a76"), 52_881_649, Venue::AeroSlipstream),
];
const UNICHAIN: &[Factory] = &[(unichain::VELO_FACTORY, unichain::VELO_START, Venue::VelodromeSlipstream)];

const PANCAKE_V3_FACTORY: [u8; 20] = hex!("0bfbcf9fa4f9c56b0f40a671ad40e0805a091865");

impl Network {
    pub fn v2(self, block: u64, address: &[u8]) -> Option<Venue> {
        if self != Self::Unichain {
            return None;
        }
        match <[u8; 20]>::try_from(address).ok()? {
            unichain::DYOR_FACTORY if block >= unichain::DYOR_START => Some(Venue::DyorswapV2),
            unichain::PUMP_FACTORY if block >= unichain::PUMP_START => Some(Venue::DyorPump),
            unichain::RING_FACTORY if block >= unichain::RING_START => Some(Venue::RingV2),
            _ => None,
        }
    }

    pub fn pancake_v3(self, block: u64, address: &[u8]) -> bool {
        // The same address was deployed at a different height on each chain.
        let start = match self {
            Self::Ethereum => 16_950_686,
            Self::Base => 2_912_007,
            Self::Bsc => 26_956_207,
            Self::Unichain => return false,
        };
        address == PANCAKE_V3_FACTORY && block >= start
    }

    pub fn slipstream(self, block: u64, address: &[u8]) -> Option<Venue> {
        let factories = match self {
            Self::Bsc => return None,
            Self::Ethereum => ETHEREUM,
            Self::Base => BASE,
            Self::Unichain => UNICHAIN,
        };
        factories
            .iter()
            .find_map(|(factory, start, venue)| (address == factory && block >= *start).then_some(*venue))
    }
}
