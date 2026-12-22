# Repository guidance

EVM DEX Substreams: swaps and pool state from Firehose blocks. Created on
2026-10-13 at the owner's direction, split from
`pinax-network/substreams-evm-extended` (which keeps the balance packages)
and taking over the DEX code of `pinax-network/substreams-evm`.

## Scope and formats

- Every package emits **native protobuf** (`map_*` modules), so native
  Substreams ClickHouse/Postgres sinks can consume it directly later.
- For the Token API today, an `evm-dex` `db_out` writes the ClickHouse
  tables the Token API reads, with the SQL embedded in its manifest's `sink:`
  section. The design is substreams-evm's v0.8.0 unified swaps
  (`dex.swaps.v1`, tag `evm-dex-v0.8.0`, `9663b25`), chosen by the owner on
  2026-10-13. It was never deployed: check parity against the production
  v0.5.0 tables before the Token API switches.
- Every package exposes a plain-Rust projection (`project(...)`) that a
  host can call on a decoded `Block` without the Substreams runtime.
  Fireparq uses its own native event tables. Compare both paths with
  the same receipts. Handlers compile only for wasm32
  (`#[cfg(target_arch = "wasm32")] mod handler`). Swaps need pool metadata
  across blocks, so their projection takes a pool lookup the caller provides.
- For protocol, pool, swap or hook additions follow
  [Add a DEX protocol](.agents/skills/add-dex-protocol/SKILL.md).
  Check the shared binding first. New or changed ABI layouts, generated
  event readers and decoder tests belong in `substreams-abis` first.
  Pin the reviewed revision in [the venue crate](dex/venue-swaps/Cargo.toml)
  and use its shared `match_and_decode_strict` readers. Preserve the
  workspace dependency for the released modules. Keep
  venue policy, pool state and normalization here. Do not vendor ABIs
  or implement local fallback decoders.

## Provenance

- `dex/pool-state` and its protos were imported with their history from
  substreams-evm-extended (`main` at `cd85495`); commit messages name that
  repository's pull requests explicitly. The owner's hold on its live
  Substreams, Firehose and RPC checks stays in force until reauthorized.
- The swaps, pools and `db_out` code is ported from substreams-evm `main`
  (`333e8c8`) and tag `evm-dex-v0.8.0` (`9663b25`), from substreams 0.7.6,
  prost and substreams-abis v1.5.0 to the toolchain below. Record the source
  commit of every ported file in its package README. `dex/pools`, `dex/swaps`,
  `evm-dex` and the `common` crate keep v0.8.0's output exactly, including
  behaviour that looks wrong (the "Kept from v0.8.0" sections of
  `dex/swaps/README.md` and `evm-dex/README.md`); changing it is a separate
  change the owner approves.
- The per-protocol raw-event packages (`dex/<protocol>`) and
  `dex/foundational-store` are ported the same way, from tag
  `evm-dex-v0.8.0`, and likewise keep v0.8.0's output (each README's "Kept
  from v0.8.0").
- Both keep it for every block v0.8.0 accepts; the one exception is in
  [Accepted differences from v0.8.0](dex/swaps/README.md#accepted-differences-from-v080).
- `dex_pools::project_verified` (`dex/pools/src/verify.rs`) and
  `dex/pool-store` are new, not ported (issue #10): they verify `dex/pools`'s
  decoded entries (dropping some, re-keying Curve factory events) and never
  change what `project`, `store_pools` or `map_pools` emit.
- `dex/swaps-foundational-store` is new too: `dex/swaps`' decoding with pools
  from the hosted Foundational Store `evm_dex_pool_store@v0.9.0`, as
  substreams-evm `dex-swaps` v0.7.0 read its store. The hosted pool store's
  `map_pool_entries` module hash must not change (owner, 2026-12-03): every
  pool-store input, `dex/pools` included, stays as released in v0.9.0, and CI
  checks the hash. Item order and line numbers in `dex/swaps/src/lib.rs`,
  and the features its own build enables, also shape the released `dex_swaps`
  WASM; add new items at the end of the file. Crate versions in `Cargo.toml`
  feed the WASM too, so a release leaves existing crates' versions as they are.

## Toolchain and validation

`rust-toolchain.toml` pins Rust 1.99.0 exactly (a point release: the WASM
embeds `/rustc/<commit>`). The workspace is on substreams 0.8.0,
substreams-ethereum 0.12.0 and buffa 0.9.2. `proto/src/pb` is generated
from `proto/v1` by `buf generate` in `proto/`; only `pb/mod.rs` is written by
hand. Package Makefiles build WASM with `--locked` and the `RUSTFLAGS` of
`build.mk`, which remap the checkout, `CARGO_HOME` and the Rust sources.

Offline validation, all with warnings denied: formatting, workspace tests,
Clippy for all targets on the host and wasm32, a wasm32 check and rustdoc.
Keep regression tests in Rust inside the package crates, with captured-block
fixtures; verify new work ad hoc and report the method and results in the
pull request.

## Releases and deployment

Releases are plain `v<version>` tags starting at `v0.9.0`, so the Token API
databases (`<chain>:evm-dex@<version>`) never collide with substreams-evm's
`evm-dex` v0.5–v0.8. The Token API live sink takes the release's spkg URL as
`SPKG_URL`. Release spkgs come from CI's Linux build, never a local pack.

Pushing a `v<version>` tag on a `main` commit runs `.github/workflows/release.yml`:
it builds every package that has a Makefile on the pinned toolchain, packs it
with the pinned Substreams CLI, and attaches the spkgs, `SHA256SUMS` and
`INFO.txt` (module hashes) to a draft release. Every packaged manifest must
carry the tag's version, or the release fails. Review the draft's assets, add
the notes, then publish it. Every pull request runs the same build without
releasing. A new package is released once it has a Makefile, a unique package
name and the release's version.

## Live use

Every live Substreams, Firehose, RPC or sink step needs the owner's explicit
OK for that step. Keep credentials in environment variables only, and never
write internal hostnames, endpoints or secrets into this public repository.
