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

// Each reviewed PoolManager initialization was paired with an EulerSwap V1
// PoolDeployed event from the official factory in the same receipt.
const DIRECT_EULER: [Hook; 7] = [
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("0a264c7ab427a3d6b7683133bcba493fc401c5bb446450a697d665cad6946ed0"),
        address: hex!("38d285ec702d344467715ff1f482591b01ad68a8"),
        start: 19_000_629,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("d4e1b422ce6f82ebdbfda5b0a82a1de2d56f5709786846a8cb96528805cb635b"),
        address: hex!("2ca1b22b8e3df0315d48d66ed5fa9610940f28a8"),
        start: 21_241_544,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("9245fd2c018c20913c2f08cd08a8c313899fe201bc08eb57ba1bd2325589d49b"),
        address: hex!("cebf7655e093c1264be5782fd9db80316a3168a8"),
        start: 21_606_816,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("b7d3ca81bdc6d29ade85dd5d8fa44967cb774075559a4c08ed63eb5677ad85a9"),
        address: hex!("1bf6f391ed0d7dfede256c085f696006f3a3e8a8"),
        start: 21_806_594,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("671aca36c8c369be9278ed847686af7e36ecf9d8aeb0af27ce2b248288320acb"),
        address: hex!("5e338ebefe7ee2e1ed4f2f440f7d5ef1426aa8a8"),
        start: 22_695_311,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("e97d693d41eeab488bedbfbebcfee35627a3ac07108982cfb867ff1516b48fe5"),
        address: hex!("b5c643879006742699d1cc2581c28f177963a8a8"),
        start: 25_219_201,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("12f86dc88023ddbaf0f5ce025c7802fa09d263bf58134cf7c05a3a6e324117c8"),
        address: hex!("c331febb7a5d8757081e4b2281cad935af53e8a8"),
        start: 25_321_303,
    },
];

const ERC4626: Hook = Hook {
    venue: Venue::Erc4626Hook,
    pool: hex!("bed85e8e08c0494d070850b24a2bd7de870fd9e7df3227fd7ddf9c713b3e1edb"),
    address: hex!("c92338e0713a1f38d06b77976e6bdd1928734888"),
    start: 44_361_746,
};

pub fn hook(number: u64, id: &[u8; 32]) -> Option<&'static Hook> {
    DIRECT_EULER.iter().chain([&ERC4626]).find(|hook| number >= hook.start && hook.pool == *id)
}

pub fn direct_euler(number: u64, address: &[u8]) -> Option<&'static Hook> {
    DIRECT_EULER.iter().find(|hook| number >= hook.start && address == hook.address)
}
