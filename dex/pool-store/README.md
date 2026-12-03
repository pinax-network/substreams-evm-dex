# DEX pool store

Verified DEX pool entries for a hosted Foundational Store, one store per chain,
backfilled from block 0 and then following the head. A consumer reads a pool's
tokens and factory by its key at a given block. The entries are the pool
creations [`dex/pools`](../pools/README.md) decodes, in its transaction and log
order, keeping only those the block proves
([`dex_pools::project_verified`](../pools/README.md#verified-projection)).
Specified in
[issue #10](https://github.com/pinax-network/substreams-evm-dex/issues/10).

| Module | Kind | Inputs | Output |
| --- | --- | --- | --- |
| `map_pool_entries` | map | `params`, `sf.ethereum.type.v2.Block` | `sf.substreams.foundational_store.model.v2.SinkEntries` |

Each entry's key is the pool's raw bytes: the 20-byte pool address, or the
32-byte Uniswap V4 pool id. Its value is a `google.protobuf.Any` of
`dex.foundational_store.v1.Pool { tokens[], factory }`, type URL
`type.googleapis.com/dex.foundational_store.v1.Pool`, the same key and value
encoding as [`dex/foundational-store`](../foundational-store/README.md).
`if_not_exist` is set, so the first writer of a key wins; a block without a
verified creation gives the empty default. `factory` is the creation event's
emitter, the Balancer V3 event's `factory`, or empty for a Curve pool read
from constructor arguments, as in `dex/pools`.

## Why verify

A store keeps the first value written for each key forever. `dex/pools`
records every matching creation event, from any contract, and Uniswap V2/V3
pair addresses (CREATE2) and V4 pool ids are predictable. A contract could
emit a creation event for a pool that does not exist yet, naming other tokens,
and the store would keep it; the real pool's swaps would then be read with the
wrong tokens. `project_verified` drops such an entry before the first-writer
rule applies, so the real creation still wins.

## What is kept

| Creation | Kept when |
| --- | --- |
| A pool that is a contract: Uniswap V1, V2, V3 (and Kyber Elastic), Aerodrome, TraderJoe, Bancor `NewConverter`, SunPump, the Curve factory events | a successful (neither reverted nor failed) CREATE or CREATE2 call of the same transaction created the key, and its caller is the event's emitter or a deployer `params` names for that emitter |
| Curve direct StableSwap deployment | always: its key is the contract the transaction itself deployed |
| Uniswap V4 `Initialize` | the emitter is a PoolManager `params` names, and the id is `keccak256(abi.encode(currency0, currency1, fee, tickSpacing, hooks))` of the event's own fields |
| Balancer V3 `PoolRegistered` | the emitter is a Vault `params` names |

A transaction without call traces proves no contract creation, so its
contract pools are dropped; this package needs blocks with call traces
(Firehose Extended blocks). `project` in `src/lib.rs` returns the dropped
entries by reason with the entries, and the WASM module logs the counts of a
block that dropped any.

How each rule was checked against the protocols' own contracts (read offline):

- **Factories that create their pools:** UniswapV2Factory `createPair` runs
  CREATE2 itself; UniswapV3Factory `createPool` deploys through its inherited
  `UniswapV3PoolDeployer`, in the factory's own context; the Uniswap V1
  factory uses `create_with_code_of`; Kyber Elastic's factory runs CREATE2 in
  `BaseSplitCodeFactory._create`; Aerodrome's `PoolFactory` and TraderJoe's
  `LBFactory` clone deterministically from the factory; Curve's factories use
  `create_forwarder_to`. A factory behind a proxy runs CREATE in the proxy's
  context, which is also the log's emitter.
- **A separate deployer:** PancakeSwap V3's factory logs `PoolCreated`, but
  `PancakeV3PoolDeployer.deploy` (callable by the factory only) runs the
  CREATE2. Without its `deployers` entry these pools are dropped.
- **Uniswap V4:** v4-core's `PoolIdLibrary.toId` is `keccak256(poolKey,
  0xa0)`, the five words of `abi.encode(PoolKey)`. Only the configured
  PoolManager is trusted; the id check proves the tokens belong to the id.
- **Balancer V3:** the Vault registers a pool once (`PoolAlreadyRegistered`),
  and a pool may be registered after the transaction that deployed it, so the
  rule trusts the Vault and does not ask for a creation in the same
  transaction. The Vault's first registration is the one the Vault itself
  uses.

## Params

`map_pool_entries`'s `params` sets exactly three keys, joined by `&`, each
once: `uniswap_v4_pool_managers`, `balancer_v3_vaults` and `deployers`. A value
is a comma-separated list, empty for none. Addresses are `0x` and 40 lowercase
hex digits, so a configuration has one spelling (the module hash covers the
params); a deployer entry is `factory:deployer`. Anything else fails the
module.

The manifest's params are Ethereum's:

| Key | Ethereum | Source |
| --- | --- | --- |
| `uniswap_v4_pool_managers` | `0x000000000004444c5dc75cb358380d2e3de08a90` | Uniswap's v4 deployments page (`docs`, `content/protocols/v4/deployments.mdx`) |
| `balancer_v3_vaults` | `0xba1333333333a1ba1108e8412f11850a5c319ba9` | `balancer-deployments`, `v3/tasks/20241204-v3-vault/output/mainnet.json` |
| `deployers` | `0x0bfbcf9fa4f9c56b0f40a671ad40e0805a091865:0x41ff9aa7e16b8b1a8a8dc4f0efacd93d02d071c9` | PancakeSwap V3 factory and pool deployer, `pancake-v3-contracts`, `deployments/eth.json` |

Every other chain overrides all three, for example
`substreams run ... -p map_pool_entries="uniswap_v4_pool_managers=...&balancer_v3_vaults=...&deployers=..."`.
A chain without a protocol sets its list empty.

## Not covered

- **Algebra-based DEXes** (Camelot, QuickSwap V3, THENA) and **Aerodrome or
  Velodrome Slipstream**: their swaps look like Uniswap V3's, but `dex/pools`
  has no collector for their pool creations. Needed before those chains'
  backfills, not Ethereum's.
- **Bancor converters from the newer `ConverterFactory`**: it logs
  `NewConverter`, but a typed converter factory runs the CREATE, so these are
  dropped unless a `deployers` entry names that pair. `FeaturesAddition` is
  never kept: `ContractFeatures` logs a contract it did not create.
- **Curve `CryptoPoolDeployed`:** `dex/pools` keys a Curve factory event by
  the transaction's first CREATE, kept from v0.8.0. The crypto factory creates
  the LP token before the pool, so the entry is keyed by the token, not the
  pool. It verifies (the factory created the token), so this package writes
  it as `dex/pools` does.
- **`dex/swaps`** reads a V4 swap's pool by id without checking that the
  swap's emitter is that pool's PoolManager. That is a separate change.
- **SunPump** is a Tron protocol; its rule is the generic one and was not
  checked against Tron blocks.

## Host API

`dex_pool_store::project(&eth::Block, &Verification) -> Result<(SinkEntries,
Dropped), Error>` builds the entries without the Substreams runtime, and
`parse_params(&str) -> Result<Verification, Error>` reads the params.
`ETHEREUM_PARAMS` is the manifest's string.

## Provenance

New in this repository; nothing is ported. The entries come from `dex/pools`'s
collectors (ported from substreams-evm `evm-dex-v0.8.0`, `9663b25`), and the
encoding follows `dex/foundational-store`'s `push_pool_entry`.

## Validation

`cargo test -p dex-pools -p dex-pool-store` covers each rule with synthetic
blocks whose topic 0 is the Keccak-256 of the event signature: real creations
kept; a forged `PairCreated` ahead of the real one dropped while the real one
wins; creations without their CREATE, by a reverted or failed CREATE, by
another contract, or in a transaction without call traces dropped; a
configured deployer kept and an unconfigured one dropped; V4 from a foreign
emitter, with a mismatched id, and with an out-of-range fee or tickSpacing
dropped, and with a negative tickSpacing kept; Balancer V3 from a foreign
Vault dropped; with everything verified, output equal to `dex_pools::project`
in order and first writer; the params' strictness and the entries' encoding.
No captured-block fixture or live run backs this package yet.

## Build

From the repository root, with the pinned toolchain:

```sh
make -C dex/pool-store build   # WASM, with the build.mk path remaps
make -C dex/pool-store pack    # out/evm-dex-pool-store-v0.9.0.spkg
```

Committed spkgs come from CI's Linux build, never a local pack.
