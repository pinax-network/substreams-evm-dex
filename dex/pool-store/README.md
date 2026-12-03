# DEX pool store

Verified DEX pool entries for a hosted Foundational Store, one store per chain,
backfilled from block 0 and then following the head. A consumer reads a pool's
tokens and factory by its key at a given block. The entries are the pool
creations [`dex/pools`](../pools/README.md) decodes, in its transaction and log
order, keeping only those the block proves
([`dex_pools::project_verified`](../pools/README.md#verified-projection)).
Specified in
[issue #10](https://github.com/pinax-network/substreams-evm-dex/issues/10).

The hosted store `evm_dex_pool_store@v0.9.0` is this package's
`map_pool_entries` as released in v0.9.0, hash
`8dbee47855ead1f8a4422fc8d00d07ced98a8531`, and
[`dex/swaps-foundational-store`](../swaps-foundational-store/README.md) reads
it. A change here or in [`dex/pools`](../pools/README.md), whose code this
WASM links, that changes the hash makes a new store, with a new name and a new
full-history backfill; the release workflow fails until the check is updated.

**Status: synthetic tests only.** Every rule below is tested on synthetic
blocks. No captured block and no live run backs this package yet; check it
against real blocks before a backfill relies on it.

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
emitter or the Balancer V3 event's `factory`, as in `dex/pools`.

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
| A pool that is a contract: Uniswap V1, V2, V3 (and Kyber Elastic), Aerodrome, TraderJoe, Bancor `NewConverter`, SunPump | a successful (neither reverted nor failed) CREATE or CREATE2 call created the key as a direct child of the call that emitted the event, with the emitter as caller; or a deployer `params` names for that emitter created it, in a call the emitter made from that same call |
| Curve factory events (`PlainPoolDeployed`, `MetaPoolDeployed`, `CryptoPoolDeployed`) | the event names no pool, so the key is the one contract the emitting call created itself, other than a `CryptoPoolDeployed`'s LP token; none or several candidates drop it |
| Curve direct StableSwap deployment (constructor arguments) | never |
| Uniswap V4 `Initialize` | the emitter is a PoolManager `params` names, and the id is `keccak256(abi.encode(currency0, currency1, fee, tickSpacing, hooks))` of the event's own fields |
| Balancer V3 `PoolRegistered` | the emitter is a Vault `params` names |

Binding the CREATE to the emitting call, not just to the transaction, matters
when one transaction creates several pools: a contract that re-enters a
factory, or calls it twice, cannot have one call's event verified by another
call's CREATE. `dex/pools` keys a Curve factory event by the transaction's
first CREATE instead, which a re-entrant coin (the old Curve factory calls the
coin's `approve` between creating a pool and logging it) or the crypto
factory's LP token makes another contract; this package keys it by the pool,
so the two can differ for those pools.

A transaction without call traces proves no contract creation, so its
contract pools and Curve factory pools are dropped; this package needs blocks
with call traces (Firehose Extended blocks). `project` in `src/lib.rs` returns the dropped
entries by reason with the entries, and the WASM module logs the counts of a
block that dropped any.

How each rule was checked against the protocols' own contracts (read offline):

- **Factories that create their pools:** UniswapV2Factory `createPair` runs
  CREATE2 itself; UniswapV3Factory `createPool` deploys through its inherited
  `UniswapV3PoolDeployer`, in the factory's own context; the Uniswap V1
  factory uses `create_with_code_of`; Kyber Elastic's factory runs CREATE2 in
  `BaseSplitCodeFactory._create`; Aerodrome's `PoolFactory` and TraderJoe's
  `LBFactory` clone deterministically from the factory; Curve's old factory
  uses `create_forwarder_to` and the stableswap-ng factory, whose
  `PlainPoolDeployed(address[],…)` the decoder reads, `create_from_blueprint`.
  Each runs the CREATE in the same call that logs the
  creation. A factory behind a proxy runs CREATE in the proxy's context,
  which is also the log's emitter.
- **Curve factory events:** the stableswap-ng factory creates the pool with
  `create_from_blueprint` before logging; the old factory's
  `deploy_plain_pool` and `deploy_metapool` create it with
  `create_forwarder_to` (the old `PlainPoolDeployed(address[4],…)` signature is
  not decoded; `MetaPoolDeployed` is the same in both), call the
  coins' `approve`, then log; the crypto factory's `deploy_pool` creates the
  LP token, then the pool, then logs `CryptoPoolDeployed` naming the token.
- **Curve constructor arguments:** `dex/pools` reads the last eight words of
  any deployment's input as 3pool's constructor (`_owner`, `_coins[3]`,
  `_pool_token`, `_A`, `_fee`, `_admin_fee`). Of the 33 pools in
  `curvefi/curve-contract`, only 3pool has that layout. Fourteen metapools
  (`_owner`, `_coins[2]`, `_pool_token`, `_base_pool`, `_A`, `_fee`,
  `_admin_fee`) have the same eight types, so they read as 3-coin pools whose
  third coin is the LP token; the seven 2-coin pools with an owner (stETH
  among them) have seven words, so the reader takes the word before them as
  the owner and the owner as coin 0. Zero-padded address words and the
  bounds (`_A` ≤ `MAX_A`, `_fee` ≤ `MAX_FEE`, `_admin_fee` ≤
  `MAX_ADMIN_FEE`) pass every metapool, and a 2-coin pool whenever the word
  before its arguments starts with 12 zero bytes; any other contract whose
  input ends in eight such words reads the same way. No check on the input
  alone tells these apart, so the entries are dropped.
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
- **Curve pools deployed directly** (3pool and the other pools of
  `curvefi/curve-contract`, deployed by a wallet rather than a factory): no
  entry, since their constructor arguments cannot be verified (above). A
  reviewed per-chain list of these pools, or Curve's registry, could add them
  later.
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
wins; creations without their CREATE, of another address, by a reverted or
failed CREATE, by another contract, outside the emitting call, or in a
transaction without call traces dropped; a configured deployer kept, and one
configured for another factory, unconfigured, or called from another call
dropped; V4 from a foreign emitter, with a mismatched id, and with an
out-of-range fee or tickSpacing dropped, and with a negative tickSpacing, the
dynamic-fee flag `0x800000` or the largest static fee kept; Balancer V3 from a
foreign Vault dropped; Curve constructor entries dropped (non-Curve init
code, a 2-coin layout, a metapool layout, 3pool) while a later creation of the
same address is kept; Curve factory pools keyed by the emitting call's own
CREATE, a re-entrant `deploy_metapool` keyed per call, a `CryptoPoolDeployed`
keyed by the pool and not its LP token, and none or several candidates
dropped; with everything verified, output equal to `dex_pools::project` in
order and first writer; the params' strictness and the entries' encoding.
Each of these mutations of the rules fails a test: dropping the created
address check, the emitting-call binding, the deployer call's binding, the
Curve factory pool's binding or its LP-token exclusion, rejecting 3-byte fees,
and writing `project`'s Curve constructor entry after the logs.

No captured block or live run backs this package yet.

## Build

From the repository root, with the pinned toolchain:

```sh
make -C dex/pool-store build   # WASM, with the build.mk path remaps
make -C dex/pool-store pack    # out/evm-dex-pool-store-v0.9.1.spkg
```

Committed spkgs come from CI's Linux build, never a local pack.
