# Venue swaps for Unichain, Ethereum, Base and BSC

Choose the package for the chain. Each emits only `Swap` rows in
`dex.swaps.v1.Events` from successful receipt logs. Each maintains its own
first-creation store and needs neither call traces nor a hosted store.

| Network | Chain ID | Package | Map | Store start |
| --- | ---: | --- | --- | ---: |
| unichain | 130 | [`dex_venue_swaps`](substreams.yaml) | `map_events` | 626,917 |
| mainnet | 1 | [`dex_venue_swaps_mainnet`](../venue-swaps-mainnet/substreams.yaml) | `map_mainnet_events` | 9,562,480 |
| base | 8453 | [`dex_venue_swaps_base`](../venue-swaps-base/substreams.yaml) | `map_base_events` | 2,912,007 |
| bsc | 56 | [`dex_venue_swaps_bsc`](../venue-swaps-bsc/substreams.yaml) | `map_bsc_events` | 26,956,207 |

## Reviewed deployments

| Chain | Protocol ID | Family | Project | Version | First eligible block | Trusted factory or hook |
| --- | --- | --- | --- | --- | ---: | --- |
| Unichain | 15 | `velodrome_slipstream` | velodrome | slipstream | 9,386,540 | `0x04625b046c69577efc40e6c0bb83cdbafab5a55f` |
| Unichain | 16 | `dyorswap_v2` | dyorswap | 2 | 626,917 | `0x6c86ab200661512fdbd27da4bb87df15609a2806` |
| Unichain | 17 | `eulerswap` | eulerswap | 1 | 25,219,201 | `0xb5c643879006742699d1cc2581c28f177963a8a8` |
| Unichain | 18 | `erc4626_hook` | erc4626 | hook | 44,361,746 | `0xc92338e0713a1f38d06b77976e6bdd1928734888` |
| Unichain | 24 | `curve_crypto_ng` | curvefi | cryptoswap_ng | 31,587,515 | `0xc9fe0c63af9a39402e8a5514f9c43af0322b665f` |
| Ethereum | 19 | `aero_slipstream` | aero | slipstream | 26,238,245 | `0xf4fd2e6c5b60c5b365cd1b96dd6245e6d60414c2` |
| Base | 19 | `aero_slipstream` | aero | slipstream | 52,881,649 | `0x9cb220581b91b0c83223012fe69688b92ad07a76` |
| Base | 20 | `aerodrome_slipstream` | aerodrome | slipstream | 13,843,704 | `0x5e7bb104d84c7cb9b682aac2f3d509f5f406809a` |
| Base | 20 | `aerodrome_slipstream` | aerodrome | slipstream | 36,953,918 | `0xade65c38cd4849adba595a4323a8c7ddfe89716a` |
| Ethereum | 21 | `pancakeswap_v3` | pancakeswap | 3 | 16,950,686 | `0x0bfbcf9fa4f9c56b0f40a671ad40e0805a091865` |
| Base | 21 | `pancakeswap_v3` | pancakeswap | 3 | 2,912,007 | `0x0bfbcf9fa4f9c56b0f40a671ad40e0805a091865` |
| BSC | 21 | `pancakeswap_v3` | pancakeswap | 3 | 26,956,207 | `0x0bfbcf9fa4f9c56b0f40a671ad40e0805a091865` |

[Additional Ethereum deployments and receipts](../venue-swaps-mainnet/README.md)
cover protocol IDs 22–30. Start Ethereum from the earliest Balancer factory
when rebuilding this store. Existing legacy pool stores stay separate.

The blocks mark first code for the factories and the reviewed pool's
initialization for each hook. The project and version columns give the
corresponding dataset labels. The protobuf carries the numeric ID.

## Which swaps qualify

- Slipstream uses the factory's `PoolCreated(address,address,int24,address)`
  with indexed tick spacing from 1 through 16,383. The pool emits V3-shaped
  swaps with opposite signs. Positive is input.
- [PancakeSwap V3](https://developer.pancakeswap.finance/contracts/v3/addresses)
  uses the same factory address on three chains. Keep their pool registries
  separate. The V3 `PoolCreated` fee must be below 1,000,000 and tick spacing
  must be from 1 through 16,383. Only the seven-word PancakeSwap `Swap` qualifies.
  The positive delta is input and the negative delta is output. Both uint128
  protocol fees remain metadata in the raw log. They do not change the amounts.
- Unichain [Curve TwoCrypto NG](https://docs.curve.finance/developer/deployments/amm)
  uses the coin order of the approved factory's [deployment](https://uniscan.xyz/tx/0xeb1690f29d21b189c53efe570a83c1946ee68e7c06352081267d1e0bc5f1a089#eventlog).
  The [receipt fixture](tests/fixtures/unichain-curve.json) pairs it with
  [log 21 at block 66,920,401](https://uniscan.xyz/tx/0x46cacc5ffab9f5fe217dc523e06568c5ea55eddc9f9f923eb618c49482afd288#eventlog)
  and [log 9 at block 66,966,175](https://uniscan.xyz/tx/0xc884891887919eed6e3c3764be241c92e43420693805dcb77e48575f49c9a544#eventlog).
  Both use the sold and bought coin indices and executed amounts in `TokenExchange`.
- DYORSwap uses the factory's V2-shaped `PairCreated` and the pair's `Swap`.
  Exactly one token enters and the other leaves.
- Both hooks use Unichain PoolManager
  `0x1f98400000000000000000000000000000000004`. For each `Initialize`, the
  manager, hook and PoolId must match [the reviewed deployment](src/unichain.rs).
  The ordered currencies, fee, tick spacing and hook must hash to that ID.
  Only a zero/zero manager `Swap` with a matching hook event at the immediately
  preceding block index in the same receipt qualifies. The sender must match.
  The manager log supplies the row's block index, address, topics and data.
  The swap's factory is the manager and its pool is the 32-byte ID.
- EulerSwap's `Swap` must pay the manager. The four input/output fields give
  the **net amounts reported by the hook**. Gross wallet transfers can differ.
  The final two reserves are excluded.
- ERC-4626 `HookSwap` must name the pool and report nonzero opposite signs.
  The [deployed hook](https://uniscan.xyz/address/0xc92338e0713a1f38d06b77976e6bdd1928734888#code)
  emits a positive input for exact-input swaps and a negative input for
  exact-output swaps. To identify the input asset, require exactly one
  ERC-20 `Transfer` of a pool currency from PoolManager to the hook in
  the same receipt, after any previous `HookSwap` by this hook and before
  the current one. The transfer value must equal the absolute delta for
  that currency. Missing, conflicting or ambiguous evidence skips the swap.
  Preserve input transfers when filtering logs for this package.

Ordinary nonzero V4 manager swaps and ETH/WETH wraps are outside this package.

All amounts are positive integer strings in token base units. The user is
the transaction origin (`tx.from`). A matching signature alone cannot register
a pool. Repeated creations cannot change asset order or earlier swaps.

## Consuming the results

Use [this package's descriptor](proto/dex-swaps.proto) for protocol names.
It adds sixteen enum values to the existing wire layout. The released Rust
bindings preserve those values in `swap.protocol.to_i32()`. The old Token API
`db_out` has no mapping for these IDs. Keep the two descriptors separate.

**Deduplicate when combining with legacy swaps.** A resolved DYORSwap pair
may already have a Uniswap V2 label. A host that supplies Slipstream pool
metadata can also see V3-shaped swaps under legacy labels. Keep the venue
row and anti-join legacy **swaps** on `(chain, block_hash, block_index)` before
combining. Retain fee and initialization rows separately. The clock or input
block provides the block hash. A transaction can contain several real swaps.

For native Rust, start at the chain's store start or seed from this package's
complete earlier creations on that chain. The block type carries no chain ID,
so bind it to the source before projection. `project_on` rejects other IDs.
`project` is the Unichain-only shorthand. Roll back orphaned blocks.

```rust
let mut pools = std::collections::BTreeMap::new();
for (chain, block) in finalized_blocks {
    let out = dex_venue_swaps::project_on(chain, &block, |id, key| {
        pools.get(&(id, key.to_vec())).cloned()
    })?;
    consume(chain, block.hash, out.events)?;
    pools.extend(out.pools.into_iter().map(|(key, pool)| ((chain, key), pool)));
}
```

For WASM, each manifest selects a fixed pair of handlers in the shared
binary. Each store prefixes pool keys with the chain ID and uses
`set_if_not_exists`. The map reads the
state at block start and stages earlier creations as it walks the logs.
Missing receipts and non-increasing block indices fail the block.

## Offline verification

```sh
cargo test --locked -p dex-venue-swaps
make -C dex/venue-swaps pack
make -C dex/venue-swaps-mainnet pack
make -C dex/venue-swaps-base pack
make -C dex/venue-swaps-bsc pack
```

The [Unichain](tests/fixtures/unichain.json), [Aero and Aerodrome](tests/fixtures/aero.json)
and [PancakeSwap V3](tests/fixtures/pancake.json) fixtures retain public block hashes,
transaction hashes and block indices for selected creations and swaps.
The fixtures omit unrelated logs and transaction metadata unused by the tests.
The [captured hook trade](https://uniscan.xyz/tx/0x7880405e5269e45030b6242e5ab3e4adfbf037f08fea8c1f5ccbe571014bb85c#eventlog)
uses the USDC transfer at log 43 to resolve the swap at logs 72 and 73.
The other transfer directions and sign combinations are synthetic test cases.
Before expanding to another chain, verify deployed factories and activation
blocks, review each hook and pool, capture corresponding creation and swap
receipts, and check exclusions and overlaps there.

## Shared ABI readers

The venue packages use [substreams-abis at d102840](https://github.com/pinax-network/substreams-abis/tree/d102840109a3caeb5658248c9e6f04bc0f99b024/src/dex).
See the [Ethereum reader list](../venue-swaps-mainnet/README.md#shared-readers)
for the additional registration and swap events.
The older packages retain the workspace pin to preserve their released module
hashes. All venue events use `match_and_decode_strict` to check the signature,
word lengths, address padding and signed or unsigned integer widths before
[applying venue rules](src/decode.rs).

| Venue | Generated event paths under `substreams_abis::dex` |
| --- | --- |
| Slipstream | `velodrome::slipstream::clfactory::events::PoolCreated`, `uniswap::v3::pool::events::Swap` |
| PancakeSwap V3 | `pancakeswap::v3::factory::events::PoolCreated`, `pancakeswap::v3::pool::events::Swap` |
| Curve TwoCrypto NG | `curvefi::twocryptofactory::events::TwocryptoPoolDeployed`, `curvefi::cryptoswapng::events::TokenExchange` |
| DYORSwap V2 | `uniswap::v2::factory::events::PairCreated`, `uniswap::v2::pair::events::Swap` |
| PoolManager | `uniswap::v4::poolmanager::events::Initialize`, `uniswap::v4::poolmanager::events::Swap` |
| EulerSwap | `eulerswap::v1::eulerswap::events::Swap` |
| ERC-4626 hook | `erc4626_hook::erc4626hook::events::HookSwap` |

ERC-4626 input evidence uses `substreams_abis::standard::erc20::events::Transfer` from the same release.
