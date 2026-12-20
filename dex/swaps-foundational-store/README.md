# DEX swaps from the pool Foundational Store

[`dex/swaps`](../swaps/README.md)' `map_events`, with each pool's tokens and
factory read from a hosted Foundational Store instead of `dex-pools`'
`store_pools`. This is how substreams-evm `dex-swaps` read pools at tag
`evm-dex-v0.7.0` (`d91e976`), from `evm_dex_foundational_store@v0.6.0`, with
the [differences](#differences-from-v070) below.

`map_events(Block, foundational-store: evm_dex_pool_store@v0.9.0)` emits
`dex.swaps.v1.Events`. The decoding is `dex_swaps::project`, unchanged; only
the source of pool metadata differs.

## The store

`evm_dex_pool_store@v0.9.0` is the [`dex/pool-store`](../pool-store/README.md)
entries of release v0.9.0: `evm-dex-pool-store-v0.10.0.spkg`, module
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
| Package | `https://github.com/pinax-network/substreams-evm-dex/releases/download/v0.9.0/evm-dex-pool-store-v0.10.0.spkg` |
| Output module | `map_pool_entries` |
| Value type | `dex.foundational_store.v1.Pool` |

The store server stamps its configured value type on the values it has
flushed to disk. Values still in its fork-aware cache, above its last
irreversible block, keep the type the package wrote. A store configured with
another type therefore fails every block that finds a pool it has flushed, at
the head too, and only a check that finds nothing but recently created pools
passes: check it on a block below the store's last irreversible block.

A store the tier1 cannot query fails no block either: the request stalls, as
the Substreams host retries each query, up to 30 s per attempt and 100 ms
apart, until the request ends. A name the tier1 has not registered is dialled
as if it were an endpoint, and stalls the same way.

The name stays `@v0.9.0` across this repository's later releases while the
pool store's module hash is unchanged (CI checks it). A pool store with a new
hash is a new store, with a new name and a new full-history backfill.

## The query

Per block, `map_events` makes one `get_first` query for the keys
`dex_swaps::project` reads (`dex_swaps::pool_keys`: every receipt-log emitter,
plus the pools named by Uniswap V4 and Balancer V3 swaps and the SunPump trade
tokens), sorted. A block without logs makes no query, and a block with a
successful transaction without a receipt fails, as in `dex/swaps`.
`get_first` answers with each key's first value, whatever block stored it
(a value still in the server's cache, at or after the block that wrote it).
The Substreams host answers once the store has processed the block, so a pool
created in the same block is found, as with `store_pools` (from the
Substreams host and store server code; not yet run against a live store).

The store must run the server's default backend, Badger with time traversal,
as Pinax's stores do. With plain Badger (`--no-time-traversal`) `get_first` is
`get`, with the gap below. On a Postgres store it is a range query
(`key >= $1`), whose answer can be another key's value, labelled with the
requested key.

**Why not `get`**, which answers at the block. The store server (v0.2.3)
writes an entry that arrives while it follows the head at the irreversible
block of the flush that stores it, not at the block that created it. `get`
then misses a pool created at block C and flushed at block L for every block
from C to L-1, so a backfill or a consumer running behind would lose the
swaps on it there. `get_first` finds it at every block. In exchange, a
consumer running behind the store also sees a pool at blocks before its
creation. That matters only for an address that emitted a DEX event before its
pool was created there.

**Fake pools.** The store keeps one value per pool address, its first
verified creation. The pool store writes only creations the block proves,
each key at most once per block, with `if_not_exist`. The store server then
skips a key that already has a value, in the store and in its fork-aware
cache. Without `if_not_exist`, the cache would answer `get_first` at the head
with a later write. This needs a store built entirely by server v0.2.3 or
later: `if_not_exist` arrived in v0.2.0, and the v0.2.3 changelog asks for
earlier stores to be reprocessed for missing data.

| Answer for a key | Effect |
| --- | --- |
| `Found` with a `dex.foundational_store.v1.Pool` | the pool |
| `NotFound`, `NotFoundFinalize` | no pool: `project` treats the address as unknown |
| anything else: another number of entries, an unspecified or unknown code, a found entry without a value or under another key, a value of another type or one that does not decode | the block fails |

Failing the block, rather than leaving the pool out, keeps a misconfigured
store (another package under this name, for instance) from silently dropping
every swap.

## Differences from v0.7.0

substreams-evm `dex-swaps` v0.7.0 read `evm_dex_foundational_store@v0.6.0`
the same way, one batched `get_first` query per block, except:

- **An unexpected answer fails the block.** v0.7.0 left the pool out for any
  answer but a found `Pool` that decodes, and read a short answer only as far
  as it went.
- **Sorted keys.** v0.7.0 queried them in hash-set order.
- **The store and the decoding.** The v0.6.0 store (`evm-dex-foundational-store`'s
  `map_entries`) held every pool creation its per-protocol packages decode, so
  a fake creation could be a pool's first value. This one holds only the
  creations the block proves (next section). The decoding is `dex/swaps`, the
  port of v0.8.0.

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
deployer, and the manifest fixes the store's name, so this package is
Ethereum's. Another chain needs a store built with its own params, under its
own name, and a package that reads that name.

## Host API

`pool_keys(&eth::Block) -> Result<Vec<Vec<u8>>, Error>` gives the sorted keys
to query, or `project`'s error for a successful transaction without a receipt;
`pools(keys, QueriedEntries) -> Result<HashMap<Vec<u8>, Pool>, Error>` reads
the answer as the table above says. `dex_swaps::project(&block, &pools)` then
decodes the block. `POOL_STORE` and `POOL_TYPE_URL` are the store's name and
value type. The `map_events` handler is compiled only for wasm32.

The crate links `dex-swaps` with its `without-handler` feature, so the WASM
exports only this package's `map_events`. `dex-swaps`' own build, which
enables no feature, is unchanged: enabling one there would change its WASM and
module hash.

## Validation

Unit tests check the decoding of every answer above, the keys (sorted, and
the receipt check), the manifest's store name and value type, and swaps
through a simulated store that is fed with
`dex_pool_store::project` and answers by key with the first writer winning:
a pool from an earlier block, a pool created in the same block, and a pool
whose creation the block does not prove.

## Build

From the repository root, with the pinned toolchain:

```sh
make -C dex/swaps-foundational-store build   # WASM, with the build.mk path remaps
make -C dex/swaps-foundational-store pack    # out/dex-swaps-foundational-store-v0.10.0.spkg
```

Committed spkgs come from CI's Linux build, never a local pack.
