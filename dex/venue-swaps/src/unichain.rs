//! Only the reviewed Unichain deployments. Start blocks are first code for
//! factories and pool initialization for hooks.
use substreams::hex;

use crate::Venue;

pub const VELO_FACTORY: [u8; 20] = hex!("04625b046c69577efc40e6c0bb83cdbafab5a55f");
pub const VELO_START: u64 = 9_386_540;
pub const CLASSIC_FACTORY: [u8; 20] = hex!("31832f2a97fd20664d76cc421207669b55ce4bc0");
pub const CLASSIC_START: u64 = 9_385_988;
pub const DYOR_FACTORY: [u8; 20] = hex!("6c86ab200661512fdbd27da4bb87df15609a2806");
pub const DYOR_START: u64 = 626_917;
pub const PUMP_FACTORY: [u8; 20] = hex!("feb89bb9f7ad834c86d52985bc656cd333427ff8");
pub const PUMP_START: u64 = 7_818_036;
pub const RING_FACTORY: [u8; 20] = hex!("eee400eabfba8f60f4e6b351d8577394beb972cd");
pub const RING_START: u64 = 8_771_530;
pub const TWOCRYPTO_FACTORY: [u8; 20] = hex!("c9fe0c63af9a39402e8a5514f9c43af0322b665f");
pub const TWOCRYPTO_START: u64 = 31_587_515;
pub const TRICRYPTO_FACTORY: [u8; 20] = hex!("5702bdb1ec244704e3cbbaae11a0275ae5b07499");
pub const TRICRYPTO_START: u64 = 31_587_493;
pub const MANAGER: [u8; 20] = hex!("1f98400000000000000000000000000000000004");

pub struct Hook {
    pub venue: Venue,
    pub pool: [u8; 32],
    pub address: [u8; 20],
    pub start: u64,
}

// Each reviewed PoolManager initialization was paired with an EulerSwap V1
// PoolDeployed event from the official factory in the same receipt.
const DIRECT_EULER: [Hook; 16] = [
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
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("c6fc3244ec6b2d869ffe5f4acc498b9b5da5174c043ab115781c691b43974be4"),
        address: hex!("564ec245d0574beb629450ca5bac11b52fdba8a8"),
        start: 20_462_286,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("cc42f9c25a1a237585492594d25fc81a77783de9831141be59c0d576ffdb8edc"),
        address: hex!("283c11a5ef8e03d0be649037ec6f1e41d520e8a8"),
        start: 21_130_230,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("356cd32a1c33c70fa452caccbf1539a3f5b30d1a876f80037f33e49d8b34bc31"),
        address: hex!("a3a854ee64fdbb5db65e022f6463b873f22ea8a8"),
        start: 21_215_874,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("23305171cbdb176fb02448a78bb756c21048746f4028df5091857922c3e68897"),
        address: hex!("1e9410fca3e7b508acfe495c7217fdebae28a8a8"),
        start: 21_241_567,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("8f6ed1132a5e5b1d662700f9dfd0c2357377f36e5fa6d6639c7f0eed5600f13d"),
        address: hex!("93b856981824174f250d9da6249d15c6e9a568a8"),
        start: 21_323_283,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("25ea63aa12202462d8f8baff16eea5e203fae9f83c44dcc83d808e0ba374989c"),
        address: hex!("63cbf8f2958924db73383c0b39fff953f79be8a8"),
        start: 21_450_663,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("9fe86c3f0b9fd3b77442974846601940c6990a76d84bd3465fe8a627dd5053a9"),
        address: hex!("83a4bc5eedd162eeb4fde4de8a36ec3ebbf6a8a8"),
        start: 23_212_829,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("1f9dac60ad0f51b89a02c88e6b5e9e1a02d6085e005c3e74afce39ab63770f21"),
        address: hex!("d3cbaea0558a76942c7e9bf61f374bb5c91c28a8"),
        start: 23_213_410,
    },
    Hook {
        venue: Venue::Eulerswap,
        pool: hex!("0b95f0d1956e27489ed0bdb099189f3fe21934fbb4cbf4246ee4f8341e900465"),
        address: hex!("880c2a0b88a03817420dec5d8691a641ced3a8a8"),
        start: 25_321_186,
    },
];

// Only manager-mediated trades have been verified for this pool.
const MANAGED_EULER: Hook = Hook {
    venue: Venue::Eulerswap,
    pool: hex!("dce5f8ad1656b2c30ffc96f19705fdc1be1187e115eaeb299c83bcf9fc8f5ae1"),
    address: hex!("096404676122a7a1b5aadedd194586acf685a8a8"),
    start: 23_216_587,
};

const ERC4626: Hook = Hook {
    venue: Venue::Erc4626Hook,
    pool: hex!("bed85e8e08c0494d070850b24a2bd7de870fd9e7df3227fd7ddf9c713b3e1edb"),
    address: hex!("c92338e0713a1f38d06b77976e6bdd1928734888"),
    start: 44_361_746,
};

pub fn hook(number: u64, id: &[u8; 32]) -> Option<&'static Hook> {
    DIRECT_EULER
        .iter()
        .chain([&MANAGED_EULER, &ERC4626])
        .find(|hook| number >= hook.start && hook.pool == *id)
}

pub fn direct_euler(number: u64, address: &[u8]) -> Option<&'static Hook> {
    DIRECT_EULER.iter().find(|hook| number >= hook.start && address == hook.address)
}
