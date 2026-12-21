//! Only the reviewed Unichain deployments. Start blocks are first code for
//! factories and pool initialization for hooks.
use substreams::hex;

use crate::Venue;

pub const VELO_FACTORY: [u8; 20] = hex!("04625b046c69577efc40e6c0bb83cdbafab5a55f");
pub const VELO_START: u64 = 9_386_540;
pub const DYOR_FACTORY: [u8; 20] = hex!("6c86ab200661512fdbd27da4bb87df15609a2806");
pub const DYOR_START: u64 = 626_917;
pub const TWOCRYPTO_FACTORY: [u8; 20] = hex!("c9fe0c63af9a39402e8a5514f9c43af0322b665f");
pub const TWOCRYPTO_START: u64 = 31_587_515;
pub const MANAGER: [u8; 20] = hex!("1f98400000000000000000000000000000000004");

pub struct Hook {
    pub venue: Venue,
    pub pool: [u8; 32],
    pub address: [u8; 20],
    pub start: u64,
}

const HOOKS: [Hook; 2] = [
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("e97d693d41eeab488bedbfbebcfee35627a3ac07108982cfb867ff1516b48fe5"),
        address: hex!("b5c643879006742699d1cc2581c28f177963a8a8"),
        start: 25_219_201,
    },
    Hook {
        venue: Venue::Erc4626Hook,
        pool: hex!("bed85e8e08c0494d070850b24a2bd7de870fd9e7df3227fd7ddf9c713b3e1edb"),
        address: hex!("c92338e0713a1f38d06b77976e6bdd1928734888"),
        start: 44_361_746,
    },
];

pub fn hook(number: u64, id: &[u8; 32]) -> Option<&'static Hook> {
    HOOKS.iter().find(|hook| number >= hook.start && hook.pool == *id)
}
