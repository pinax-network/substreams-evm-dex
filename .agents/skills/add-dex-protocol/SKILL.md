---
name: add-dex-protocol
description: Add or review an EVM DEX protocol, event or deployment for Substreams swaps and pools. Check shared ABI bindings, protocol attribution, receipt parity and existing package compatibility.
---

# Add a DEX protocol

Read the [repository constraints](../../../AGENTS.md) before changing a
package. Record the chain, venue, version, deployment address and activation
block. Pair a public registration receipt with a successful trade from that
pool. For a [route without a pool](../../../dex/venue-swaps-mainnet/README.md#goliath-routes),
record the emitter and execution evidence and exclude it from pool volume.

## Resolve every ABI upstream

1. Read the [venue dependency](../../../dex/venue-swaps/Cargo.toml) and its
   resolved revision in [Cargo.lock](../../../Cargo.lock). For each pool
   creation, initialization, registration, swap or hook event, compare the
   verified contract with the JSON and generated Rust type in
   [substreams-abis](https://github.com/pinax-network/substreams-abis).
   Check field order, signed widths, indexed positions, anonymous flag and
   meaning. The same topic can hide a different assignment of indexed fields.
2. Reuse an exact binding even when the project or factory changes. Record
   its module path. For a missing or changed layout, first add the verified
   JSON, generated Rust reader, module exports and decoding tests in
   `substreams-abis`. Include a real receipt and malformed input. Fix gaps
   in decoding or canonical encoding checks upstream. Link the upstream
   change and keep integration pending until the binding is available.
3. Pin the full reviewed commit in `dex/venue-swaps/Cargo.toml` as `rev`.
   Verify the lockfile's Git source and commit it with the manifest. If a
   release tag points to a different merge commit, compare the upstream
   trees and record the exact revision tested. Keep the [workspace pin](../../../Cargo.toml)
   at `v2.0.0` to protect [released module hashes](../../../AGENTS.md#provenance).
4. Use `match_and_decode_strict` for [venue events](../../../dex/venue-swaps/src/decode.rs)
   and [registrations](../../../dex/venue-swaps/src/deployments.rs). Add any
   missing strict reader upstream, even if the ordinary binding exists.
   Keep ABI JSON, generated code, literal topic dispatch tables, byte offsets
   and hand-written field decoders out of this repository. Never introduce
   a temporary local parser to unblock a missing upstream binding.

## Verify the DEX behavior

- Use typed fields for venue rules. Check successful execution, approved
  emitter and activation. Bind the first valid creation per chain and pool
  key in block and log order. Preserve asset order for multi-token pools.
  A later claim cannot replace it. If a new deployment predates the
  [chain's store start](../../../dex/venue-swaps/README.md), move the start
  back and flag the required replay. Native callers can also seed from
  complete earlier creation history for that chain.
- Keep the [receipt evidence](../../../dex/venue-swaps/README.md#which-swaps-qualify)
  needed for Unichain managed swaps. Match the hook to the next zero/zero
  manager swap in the same receipt by pool and sender. Require consecutive
  log indices. Retain ERC-20 transfers to resolve ERC-4626 direction.
  Reject ambiguous matches.
- Resolve pool identity, direction, protocol-specific packed amounts,
  hook joins, fees, execution classification and protobuf output here.
  Require both raw legs for a swap. Keep separate pool hops distinct.
  Prefer venue swaps over legacy swaps at the same `(chain, block_hash, block_index)`.
  Keep fees and initializations separate. Exclude orders, intermediate fills
  and route totals that would count a pool execution twice.
- Test representative receipts offline, including wrong emitters, later
  conflicting claims, same-block ordering and ambiguous amounts. Where
  fireparq also consumes the events, compare the same log positions,
  projects, pool keys, asset order, amounts and rejected rows. Report
  unresolved differences before claiming parity.
- Run [venue receipt tests and package builds](../../../dex/venue-swaps/README.md#offline-verification).
  Follow [offline validation](../../../AGENTS.md#toolchain-and-validation)
  and the [CI commands](../../../.github/workflows/ci.yml). Check affected
  WASM package hashes. Record binding references and replay results in
  the PR. For an authorized [release](../../../AGENTS.md#releases-and-deployment),
  check each chain's CI-built package, `SHA256SUMS` and `INFO.txt` in the
  draft. Confirm the hosted `map_pool_entries` hash is unchanged. Live
  checks, publication and deployment remain separate decisions.
