# substreams-evm-dex

EVM DEX [Substreams](https://substreams.dev): swaps, swap fees, pool
initializations, pool metadata and pool state from Firehose blocks. Every
package emits native protobuf, and `evm-dex` writes the Token API's ClickHouse
DEX tables. Every package is also a plain Rust library that a host program,
such as firehose-parquet, can call on a decoded block without the Substreams
runtime.

Sibling repositories:
[substreams-evm-balances](https://github.com/pinax-network/substreams-evm-balances)
(native and ERC-20 balances) and
[substreams-evm-transfers](https://github.com/pinax-network/substreams-evm-transfers)
(transfer events). This repository takes over the DEX code of
[substreams-evm](https://github.com/pinax-network/substreams-evm).

## Packages

| Package | Modules | Output |
| --- | --- | --- |
| [`dex/pools`](dex/pools/README.md) (`dex_pools` v0.11.0) | `store_pools`, `map_pools` | `dex.foundational_store.v1`: each pool's tokens and factory, stored first-writer-wins by pool address, and `Pools`, the pools first created in a block |
| [`dex/pool-registry`](dex/pool-registry/README.md) (`dex_pool_registry` v0.9.0) | Native library only | Bounded first-writer metadata, seed fingerprint/completeness, staged block updates and atomic undo/finality |
| [`dex/swaps`](dex/swaps/README.md) (`dex_swaps` v0.11.0) | `map_events` (imports `dex_pools`) | `dex.swaps.v1.Events`: `Swap`, `SwapFee` and `Initialize` per transaction, for the original 14 protocols |
| [`dex/venue-swaps`](dex/venue-swaps/README.md) (`dex_venue_swaps` v0.11.0) | `store_venue_pools`, `map_events` | Unichain swaps for Velodrome Classic and Slipstream, DYORSwap V2, DyorPump, Ring V2, Curve TwoCrypto and TriCrypto NG, EulerSwap V1 direct and managed trades and ERC-4626 hooks, with a separate pool store |
| [`dex/venue-swaps-mainnet`](dex/venue-swaps-mainnet/README.md) | `store_mainnet_venue_pools`, `map_mainnet_events` | Ethereum factory and vault swaps, including Aero, PancakeSwap, Metric, Algebra, Curve, Balancer, Fluid, DODO and Maverick, plus Goliath routes |
| [`dex/venue-swaps-base`](dex/venue-swaps-base/README.md) | `store_base_venue_pools`, `map_base_events` | Base Aero and Aerodrome Slipstream and PancakeSwap V3 swaps |
| [`dex/venue-swaps-bsc`](dex/venue-swaps-bsc/README.md) | `store_bsc_venue_pools`, `map_bsc_events` | BSC PancakeSwap V3 swaps |
| [`dex/swaps-foundational-store`](dex/swaps-foundational-store/README.md) (`dex_swaps_foundational_store` v0.11.0) | `map_events` (reads the Foundational Store `evm_dex_pool_store@v0.9.0`) | `dex.swaps.v1.Events`, as `dex/swaps`, with pools from the hosted pool store instead of `store_pools` |
| [`evm-dex`](evm-dex/README.md) (`evm_dex` v0.11.0) | `db_out` (imports `dex_swaps`) | `DatabaseChanges` into the Token API DEX tables; the ClickHouse SQL is embedded in the package |
| [`dex/pool-state`](dex/pool-state/README.md) (`dex_pool_state` v0.2.0) | `map_events` | `dex.pool_state.v1.BlockPoolState`: Uniswap V2 reserves and ordered V3 pool changes from Extended blocks |
| `dex/<protocol>` (14 packages, v0.11.0) | `map_events` | every raw event of one protocol, as `<protocol>.v1.Events`: [`aerodrome`](dex/aerodrome/README.md), [`balancer`](dex/balancer/README.md), [`bancor`](dex/bancor/README.md), [`cow`](dex/cow/README.md), [`curvefi`](dex/curvefi/README.md), [`dodo`](dex/dodo/README.md), [`kyber-elastic`](dex/kyber-elastic/README.md), [`sunpump`](dex/sunpump/README.md), [`traderjoe`](dex/traderjoe/README.md), [`uniswap-v1`](dex/uniswap-v1/README.md) to [`uniswap-v4`](dex/uniswap-v4/README.md), [`woofi`](dex/woofi/README.md) |
| [`dex/foundational-store`](dex/foundational-store/README.md) (`evm_dex_foundational_store` v0.11.0) | `map_entries` (imports 11 protocol packages) | `sf.substreams.foundational_store.model.v2.SinkEntries`: each pool's tokens and factory, first writer wins, for a foundational store |
| [`dex/pool-store`](dex/pool-store/README.md) (`evm_dex_pool_store` v0.11.0) | `map_pool_entries` (params: the chain's trusted PoolManagers, Vaults and pool deployers) | `sf.substreams.foundational_store.model.v2.SinkEntries`: the `dex/pools` creations the block proves, in its write order, first writer wins, for a hosted Foundational Store |

```
sf.ethereum.type.v2.Block ──▶ dex_pools:store_pools ──┐
                 │                                    ▼
                 └──────────────────────────▶ dex_swaps:map_events ──▶ evm_dex:db_out ──▶ ClickHouse (Token API)
```

## Protocols

`dex.swaps.v1.Protocol`: Aerodrome, Balancer, Bancor, CoW, Curve, DODO, Kyber
Elastic, SunPump (Tron), TraderJoe, Uniswap V1, V2, V3 and V4, and WOOFi.
`dex/pools` records pool creations for the same list except CoW, DODO and
WOOFi, which have no pools. [`dex/swaps`](dex/swaps/README.md#protocols)
lists the events read for each protocol.

The optional [venue packages](dex/venue-swaps/README.md) add IDs 15–34 in
their [own descriptor](dex/venue-swaps/proto/dex-swaps.proto). When
[combining outputs](dex/venue-swaps/README.md#consuming-the-results), prefer
the venue swap at each `(chain, block_hash, block_index)`. Exclude route
totals such as [Goliath](dex/venue-swaps-mainnet/README.md#goliath-routes)
from pool volume.

## ClickHouse tables (`evm-dex`)

| Object | Kind | Contents |
| --- | --- | --- |
| `swaps`, `swap_fee`, `initialize` | tables | one row per event, keyed by `(minute, timestamp, block_num, tx_index, log_index, block_hash)` |
| `blocks` | table | every block that wrote a row |
| `state_ohlc_prices`, `state_pools_aggregating_by_pool`, `state_pools_aggregating_by_token`, `state_pools_fees`, `state_pools_initialize`, `state_pools_uaw` | tables fed by materialized views | OHLC prices, per-pool and per-token aggregates, fees, initializations, unique active wallets |
| `ohlc_prices`, `ohlc_prices_uaw`, `pools_by_pool`, `pools_by_token` | views | what the Token API queries |

The SQL is substreams-evm `evm-dex-v0.8.0`'s, byte for byte, and `db_out`
writes the same rows. The `db_out` param is the address encoding: `hex`, or
`tron_base58` on Tron.

## Use from Rust

Each extraction crate re-exports the block type it takes (`eth`) and its output types.
Swaps need pool metadata from earlier blocks, so the host keeps the pools,
first writer wins, and passes them in:

```rust
use std::collections::HashMap;
use dex_swaps::Pool;

let mut pools: HashMap<Vec<u8>, Pool> = HashMap::new();
for block in blocks {                       // decoded dex_swaps::eth::Block
    // Pools first created in this block. Store them before decoding its
    // swaps, as the Substreams store does.
    for created in dex_pools::project(&block)?.pools {
        let address = hex::decode(&created.address)?;
        let pool = created.pool.as_option().cloned().unwrap_or_default();
        pools.entry(address).or_insert(pool);
    }
    let events = dex_swaps::project(&block, &pools)?;                    // dex.swaps.v1.Events
    let rows = evm_dex::changes(&clock, &events, evm_dex::Encoding::Hex)?; // Token API rows
}
```

`dex_pool_state::project(&block)` and every protocol package's
`project(&block)` (for example `uniswap_v3::project`, the raw events as
`uniswap.v3.Events`) need no state across blocks; each crate's README names
its API.

For a bounded registry with atomic updates and reorg handling, use
[`dex_pool_registry`](dex/pool-registry/README.md). It accepts the existing
pool projectors' 20-byte addresses and 32-byte IDs, arbitrary bounded token
vectors and empty factories. Prepare the whole creation batch, project swaps
through its `PoolLookup`, then commit after downstream validation. Seed
completeness remains an explicit caller declaration.

## Adding a DEX protocol

Start with the [shared ABI workflow](.agents/skills/add-dex-protocol/SKILL.md).
Reuse the matching generated reader or add the missing binding and decoding
tests in [substreams-abis](https://github.com/pinax-network/substreams-abis)
first. This repository consumes typed events to identify venues, maintain
pool metadata and normalize swaps. Include the binding revision and replay
evidence with the protocol change.

## Build and test

The toolchain is pinned in `rust-toolchain.toml` (Rust 1.99.0). The workspace
is on substreams 0.8.0, substreams-ethereum 0.12.0, buffa 0.9.2 and
substreams-abis `v2.0.0` for the existing modules. Only the new venue packages
use the [newer shared readers](dex/venue-swaps/README.md#shared-abi-readers).

```sh
cargo test --locked --workspace
make -C evm-dex build schema pack   # dex/pools, dex/swaps and evm-dex WASM; out/evm-dex-v0.11.0.spkg
```

CI runs formatting, tests, Clippy on the host and wasm32, a wasm32 check and
rustdoc, all with warnings denied. Release spkgs come from CI's Linux build
(`.github/workflows/release.yml`, on a `v<version>` tag): module hashes depend
on the build host.

## Deploy

Releases are plain `v<version>` tags starting at `v0.9.0`. Each chain gets
its own database, `<chain>:evm-dex@<version>`; those names never collide
with substreams-evm's `evm-dex` v0.5–v0.8 databases. The Token API live sink
takes the release spkg as `SPKG_URL`. Production runs substreams-evm's
v0.5.0 today: check parity against its tables before the Token API switches.

## Provenance and status

- **Ported, output unchanged.** `dex/pools`, `dex/swaps`, `common`,
  `evm-dex`, the 14 protocol packages and `dex/foundational-store` come from
  substreams-evm tag `evm-dex-v0.8.0` (`9663b25`). Each package README
  records its sources.
- **Checked offline only.** Differential tests against v0.8.0 run
  unmodified gave 0 mismatches: 120,000 synthetic blocks for pools and swaps,
  120,000 synthetic cases for `db_out`, and 120,000 synthetic blocks (about
  1.8M outputs) for the protocol packages. The schema loads in
  clickhouse-local. No captured blocks yet, and nothing is live-qualified.
- **New, not ported.** `dex/pool-store` and `dex_pools::project_verified`
  ([issue #10](https://github.com/pinax-network/substreams-evm-dex/issues/10))
  keep only the pool creations a block proves; `project`, `store_pools` and
  `map_pools` are unchanged. `dex/swaps-foundational-store` reads those
  entries from the hosted store `evm_dex_pool_store@v0.9.0`, as substreams-evm
  `dex-swaps` v0.7.0 read its store.
- **Questionable v0.8.0 behaviour kept for the owner to decide.** The lists
  are in [`dex/swaps`](dex/swaps/README.md#kept-from-v080) and
  [`evm-dex`](evm-dex/README.md#kept-from-v080). Examples: a Uniswap V3 swap
  also emits a Kyber Elastic swap, Uniswap V4 direction and TraderJoe X/Y look
  reversed, and `gas_used` is the receipt's cumulative gas.
- **`dex/pool-state`** came with its history from substreams-evm-balances
  (formerly substreams-evm-extended). The owner's hold on its live checks
  stays in force.

Next: CI checks of captured-block fixtures and of every package's hash
against its release. The release workflow checks only the pool store's
`map_pool_entries` hash so far.

See [AGENTS.md](AGENTS.md) for the rules of this repository.

## License

[Apache-2.0](LICENSE)
