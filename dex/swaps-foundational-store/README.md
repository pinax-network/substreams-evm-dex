# DEX swaps from the pool Foundational Store

[`dex/swaps`](../swaps/README.md)' `map_events`, with each pool's tokens and
factory read from a hosted Foundational Store instead of `dex-pools`'
`store_pools`. This is how substreams-evm `dex-swaps` read pools at tag
`evm-dex-v0.7.0` (`d91e976`), from `evm_dex_foundational_store@v0.6.0`.

`map_events(Block, foundational-store: evm_dex_pool_store@v0.9.0)` emits
`dex.swaps.v1.Events`. The decoding is `dex_swaps::project`, unchanged; only
the source of pool metadata differs.

## The store

`evm_dex_pool_store@v0.9.0` is the [`dex/pool-store`](../pool-store/README.md)
entries of release v0.9.0: `evm-dex-pool-store-v0.9.0.spkg`, module
`map_pool_entries`, hash `8dbee47855ead1f8a4422fc8d00d07ced98a8531`. Each value
is a `dex.foundational_store.v1.Pool` keyed by the raw pool address (Uniswap
V4: the 32-byte pool id), first writer wins.

The manifest names the store; it does not import it. A Substreams tier1
resolves the name through its foundational stores config
(`--substreams-tier1-foundational-stores-config-path`, a JSON map from name to
store endpoint), so the store must be registered under exactly this name:

| Store | Value |
| --- | --- |
| Name (the config's key) | `evm_dex_pool_store@v0.9.0` |
| Package | `https://github.com/pinax-network/substreams-evm-dex/releases/download/v0.9.0/evm-dex-pool-store-v0.9.0.spkg` |
| Output module | `map_pool_entries` |
| Value type | `dex.foundational_store.v1.Pool` |

The name stays `@v0.9.0` across this repository's later releases while the
pool store's module hash is unchanged (CI checks it). A pool store with a new
hash is a new store, with a new name and a new full-history backfill.

## The query

Per block, `map_events` makes one `get_first` query for the keys
`dex_swaps::project` reads (`dex_swaps::pool_keys`: every receipt-log emitter,
plus the pools named by Uniswap V4 and Balancer V3 swaps and the SunPump trade
tokens), sorted. A block without logs makes no query. The Substreams host
answers once the store has processed the block, so a pool created in the same
block is found, as with `store_pools` (from the Substreams host code; not yet
run against a live store).

| Answer for a key | Effect |
| --- | --- |
| `Found` with a `dex.foundational_store.v1.Pool` | the pool |
| `NotFound`, `NotFoundFinalize` | no pool: `project` treats the address as unknown |
| anything else: another number of entries, an unspecified or unknown code, a found entry without a value or under another key, a value of another type or one that does not decode | the block fails |

Failing the block, rather than leaving the pool out, keeps a misconfigured
store (another package under this name, for instance) from silently dropping
every swap.

## Differences from `dex/swaps`

The store holds only the pools whose creation the block proves; see the pool
store's [What is kept](../pool-store/README.md#what-is-kept) and
[Not covered](../pool-store/README.md#not-covered). What `dex/swaps` reads from
`store_pools` (its protocol table's "Needs the stored pool" column) is then
missing for a pool without an entry: its swaps, its Curve, Balancer and Bancor
fee changes, and a Uniswap V4 `Initialize`'s factory. On Ethereum this
includes:

- pools whose creation event does not come from the contract that created
  them;
- Curve pools deployed directly (3pool and the other `curve-contract` pools);
- Bancor converters from the newer `ConverterFactory`;
- any pool created in a transaction without call traces (the store needs
  Firehose Extended blocks).

A Curve factory pool can also be keyed differently: the pool store keys it by
the contract the emitting call created, `dex/pools` by the transaction's first
CREATE. They differ only for the re-entrant cases that section describes.

The other `Initialize` and `SwapFee` events come from the creation log itself,
as in `dex/swaps`, so an unverified creation still emits them; only what the
table marks as needing the stored pool depends on the store.

The store's parameters are Ethereum's (the manifest's `map_pool_entries`
params): its Uniswap V4 PoolManager, Balancer V3 Vault and PancakeSwap V3
deployer. Another chain needs a store built with its own params, under its own
name.

## Host API

`pool_keys(&eth::Block) -> Vec<Vec<u8>>` gives the sorted keys to query, and
`pools(keys, QueriedEntries) -> Result<HashMap<Vec<u8>, Pool>, Error>` reads
the answer as the table above says. `dex_swaps::project(&block, &pools)` then
decodes the block. `POOL_STORE` and `POOL_TYPE_URL` are the store's name and
value type. The `map_events` handler is compiled only for wasm32.

The crate links `dex-swaps` with its `without-handler` feature, so the WASM
exports only this package's `map_events`. `dex-swaps`' own build, which
enables no feature, is unchanged.

## Validation

Unit tests check the decoding of every answer above, the manifest's store name
and value type, and swaps through a simulated store that is fed with
`dex_pool_store::project` and answers by key with the first writer winning:
a pool from an earlier block, a pool created in the same block, and a pool
whose creation the block does not prove.

## Build

From the repository root, with the pinned toolchain:

```sh
make -C dex/swaps-foundational-store build   # WASM, with the build.mk path remaps
make -C dex/swaps-foundational-store pack    # out/dex-swaps-foundational-store-v0.9.1.spkg
```

Committed spkgs come from CI's Linux build, never a local pack.
