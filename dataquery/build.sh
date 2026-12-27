#!/usr/bin/env bash
# Builds dataquery.wasm. The same source always gives the same file, on every computer, so that everybody can see that the
# program in this folder is made from the code in it.
#
# It needs Rust with rustup, and the WASI SDK in the folder $WASI_SDK_PATH, because SQLite and Zstandard are written in C:
# https://github.com/WebAssembly/wasi-sdk/releases/tag/wasi-sdk-34
set -euo pipefail
cd "$(dirname "$0")"

sdk=${WASI_SDK_PATH:?is the folder of the WASI SDK 34}
cargo_home=${CARGO_HOME:-$HOME/.cargo}
target=${CARGO_TARGET_DIR:-$PWD/target}
export CC_wasm32_wasip1=$sdk/bin/clang AR_wasm32_wasip1=$sdk/bin/llvm-ar

# Without the folders of this computer in the program.
same="-ffile-prefix-map=$cargo_home=/cargo -ffile-prefix-map=$target=/target"
export CFLAGS_wasm32_wasip1="--sysroot=$sdk/share/wasi-sysroot -O3 $same"
export RUSTFLAGS="--remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$PWD=/app --remap-path-prefix=$target=/target"

# SQLite without what a question never needs, and without files of its own.
export LIBSQLITE3_FLAGS="-DSQLITE_TEMP_STORE=3 -DSQLITE_OMIT_LOAD_EXTENSION -USQLITE_ENABLE_LOAD_EXTENSION
  -USQLITE_ENABLE_FTS3 -USQLITE_ENABLE_FTS5 -USQLITE_ENABLE_RTREE"

cargo build --release --locked --target wasm32-wasip1
cp "$target/wasm32-wasip1/release/dataquery.wasm" .
sha256sum dataquery.wasm
