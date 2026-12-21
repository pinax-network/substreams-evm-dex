# Balancer events

Balancer V2 weighted pool, V3 stable pool and V3 vault events. A port of substreams-evm `dex/balancer` at tag `evm-dex-v0.8.0` (`9663b25`) to substreams 0.8.0, buffa and substreams-abis v2.0.0. Its output is unchanged for every block v0.8.0 accepts, including the v0.8.0 behaviour listed under [Kept from v0.8.0](#kept-from-v080); the blocks v0.8.0 failed on malformed dynamic ABI data are an [accepted difference](../swaps/README.md#accepted-differences-from-v080) (see [Port from v0.8.0](#port-from-v080)).

`map_events(Block)` emits `balancer.v1.Events`: per successful transaction with at least one decoded log, the transaction, then each decoded log with its raw fields (address, ordinal, topics, data, block index), its emitting call (when the block has call traces; otherwise the receipt's logs, with no call) and the decoded event. Every emitter counts: nothing checks that a log comes from a known contract.

## Events

| Event | `substreams-abis` module | `Log.log` |
| --- | --- | --- |
| `SwapFeePercentageChanged(uint256)` | `balancer::v2::weightedpool` | `SwapFeePercentage` |
| `PausedStateChanged(bool)` | `balancer::v2::weightedpool` | `Paused` |
| `RecoveryModeStateChanged(bool)` | `balancer::v2::weightedpool` | `RecoveryMode` |
| `ProtocolFeePercentageCacheUpdated(uint256,uint256)` | `balancer::v2::weightedpool` | `ProtocolFeePercentage` |
| `AmpUpdateStarted(uint256,uint256,uint256,uint256)` | `balancer::v3::stablepool` | `AmpUpdateStarted` |
| `AmpUpdateStopped(uint256)` | `balancer::v3::stablepool` | `AmpUpdateStopped` |
| `Swap(address,address,address,uint256,uint256,uint256,uint256)` | `balancer::v3::vault` | `VaultSwap` |
| `LiquidityAdded(address,address,uint8,uint256,uint256[],uint256[])` | `balancer::v3::vault` | `LiquidityAdded` |
| `LiquidityRemoved(address,address,uint8,uint256,uint256[],uint256[])` | `balancer::v3::vault` | `LiquidityRemoved` |
| `PoolInitialized(address)` | `balancer::v3::vault` | `PoolInitialized` |
| `PoolRegistered(address,address,(address,uint8,address,bool)[],uint256,uint32,(address,address,address),(bool,...,address),(bool,bool,bool,bool))` | `balancer::v3::vault` | `PoolRegistered` |
| `PoolPausedStateChanged(address,bool)` | `balancer::v3::vault` | `PoolPaused` |
| `PoolRecoveryModeStateChanged(address,bool)` | `balancer::v3::vault` | `PoolRecoveryMode` |
| `AggregateSwapFeePercentageChanged(address,uint256)` | `balancer::v3::vault` | `AggregateSwapFeePercentage` |

Amounts are exact decimal strings; addresses and hashes are raw bytes.

## Host API

`balancer::project(&eth::Block) -> Result<pb::Events, Error>` runs the same decoding without the Substreams runtime, for a host program such as `firehose-parquet` that decodes blocks itself. `eth` and `pb` re-export the input and output types. The `map_events` handler is compiled only for wasm32.

`project` fails the block where v0.8.0 panicked: a successful transaction without a receipt; or a `LiquidityAdded` or `LiquidityRemoved` `kind`, or a `PoolRegistered` token type, above `u64::MAX` (`to_u64()`).

## Kept from v0.8.0

The port reproduces v0.8.0's output exactly for every block v0.8.0 accepts, including behaviour that looks wrong; changing it is a separate, owner-approved change.

1. **Narrow fields saturate.** `kind` and `token_type` (ABI `uint8`) are `min(value, u32::MAX)`; only a malformed log carries a larger value.
2. **`Transaction.gas_used`** is the receipt's cumulative gas, not the transaction's own.
3. **`StorePool`** is declared in the proto but never emitted: v0.8.0 has no store module.

## Port from v0.8.0

Every source file comes from substreams-evm `9663b25` (tag `evm-dex-v0.8.0`):

| File | Source | Changes |
| --- | --- | --- |
| `src/lib.rs` | `dex/balancer/src/lib.rs` | `map_events` body as `project(&Block)`, with `map_events` in a wasm32-only module; receipt check up front; buffa: oneof variants built with `Log::from`; `to_u64()` through `common::try_to_u64` (an error, not a panic); nested messages through `.into()` |
| `src/tests.rs` | new | one synthetic log per event type, plus the shared transaction tests |
| `substreams.yaml` | `dex/balancer/substreams.yaml` | version v0.9.0, this repository's URL, no image; same module, input and output |
| `Makefile` | `dex/balancer/Makefile` | `build` and `pack` only, with `build.mk`'s path remaps; packs to `out/` |
| `Cargo.toml` | `dex/balancer/Cargo.toml` | version 0.9.0; also an `rlib`; `common`'s `testing` feature for tests |
| `../../proto/v1/dex/balancer.proto` | `proto/v1/dex/balancer.proto` | none (byte-identical) |
| `../../common/src/create.rs` | `common/src/create.rs` | one macro implements the templates for `dex.swaps.v1` and every per-protocol package; field values unchanged |
| `../../common/src/lib.rs` | `common/src/lib.rs` | v0.8.0's `bigint_to_u64` and `bigint_to_i32`; new `try_to_u64` |

Differences from v0.8.0:

- Where v0.8.0 panicked, `project` returns an error; the block fails either way, except for the wasm32 decoding panic below.
- substreams-abis v2.0.0's readers replace v1.5.0's `ethabi` decoding and keep its accept/reject rules on a 64-bit host; every event above has the same topic 0, fields and `match_log` rules (topic count, data length) in both versions.
- On wasm32, where the released v0.8.0 ran, it rejects the block instead: v1.5.0's `ethabi` adds offsets and lengths read from the log in a 32-bit `usize` without an overflow check, so a `LiquidityAdded`, `LiquidityRemoved` or `PoolRegistered` log whose offset or length makes that sum wrap (an offset within 32 of `u32::MAX`, for one) made v0.8.0 panic, failing the block. v2.0.0's readers reject the log, so the port skips it and keeps the block: the [accepted difference](../swaps/README.md#accepted-differences-from-v080) the owner chose on 2026-10-25. This package's v0.8.0 WASM was not run, but the released `dex-swaps` WASM, with the same `ethabi` decoder, panics this way on such a `PoolRegistered` in the [released-WASM corpus](../swaps/README.md#immutable-released-wasm-comparison). On a 64-bit host both reject the log, which is what the differential run below compares.
- `TokenConfig.paysYieldFees` keeps its proto name in Rust (prost had `pays_yield_fees`); the wire format is unchanged.

## Validation

`cargo test -p balancer` runs 17 tests: one synthetic log per event type, with topic 0 the Keccak-256 of the canonical signature from the substreams-abis ABI JSON, asserting every decoded field, plus `common::transaction_tests!` (transaction, log and call metadata, the receipt fallback, reverted calls, failed transactions and a missing receipt). A differential run on 2026-10-13 fed 120,000 random synthetic blocks to this crate and to v0.8.0's (prost, substreams 0.7.6, substreams-abis v1.5.0): byte-identical `map_events` output and the same failing blocks (see the pull request). No captured-block fixture or live run backs this package yet.

## Build

From the repository root, with the pinned toolchain:

```sh
make -C dex/balancer build   # WASM, with the build.mk path remaps
make -C dex/balancer pack    # out/balancer-v0.11.0.spkg
```

Committed spkgs come from CI's Linux build, never a local pack.
