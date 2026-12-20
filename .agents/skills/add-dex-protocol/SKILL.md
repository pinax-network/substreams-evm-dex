---
name: add-dex-protocol
description: Add or review an EVM DEX protocol, event or deployment for Substreams swaps and pools. Check shared ABI bindings, protocol attribution, receipt parity and existing package compatibility.
---

# Add a DEX protocol

Read the [repository constraints](../../../AGENTS.md) before changing a
package. Record the target chain, venue, version, deployment address,
activation block and successful public creation and trade receipts.

## Resolve every ABI upstream

1. Read the dependency pin in [Cargo.toml](../../../Cargo.toml) and its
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
3. Pin the reviewed upstream tag or immutable revision in the consuming
   package and commit the lockfile. Protect the released package inputs
   and module hashes in [Provenance](../../../AGENTS.md#provenance).
   Isolate a newer dependency to new packages if a workspace-wide update
   would change a frozen package. Record the actual revision tested.
4. Import the generated event type and use its `match_and_decode` or
   equivalent typed API. See the [Aerodrome creation reader](../../../dex/pools/src/aerodrome.rs).
   Keep ABI JSON, generated code, literal topic dispatch tables, byte offsets
   and hand-written field decoders out of this repository. Never introduce
   a temporary local parser to unblock a missing upstream binding.

## Verify the DEX behavior

- Use typed fields for venue rules. Check successful execution, approved
  emitter and activation, then bind the earliest valid pool evidence in
  block and log order. Preserve ordered assets, including multi-token
  pools. A later claim cannot replace the original pair.
- Resolve pool identity, direction, protocol-specific packed amounts,
  hook joins, fees, execution classification and protobuf output here.
  Require both raw legs for a swap. Keep separate pool hops distinct.
  Avoid counting a route, order or intermediate fill again as a pool swap.
- Test representative receipts offline, including wrong emitters, later
  conflicting claims, same-block ordering and ambiguous amounts. Where
  fireparq also consumes the events, compare the same log positions,
  projects, pool keys, asset order, amounts and rejected rows. Report
  unresolved differences before claiming parity.
- Follow [offline validation](../../../AGENTS.md#toolchain-and-validation)
  and the [CI commands](../../../.github/workflows/ci.yml). Check affected
  WASM package hashes. Record binding references and replay results in
  the PR. Live checks, releases and deployments remain separate decisions.
