.DEFAULT_GOAL := pack

include ../../build.mk
build: export RUSTFLAGS := $(WASM_RUSTFLAGS)
.PHONY: build
build:
	cargo build --locked --target wasm32-unknown-unknown --release -p dex-venue-swaps

.PHONY: pack
pack: build
	mkdir -p ../../out
	substreams pack -o ../../out/{spkgDefaultName}
