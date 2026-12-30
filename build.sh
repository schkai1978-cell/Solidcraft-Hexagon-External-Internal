#!/bin/sh
# Builds the component, checks and tests the package, packs external-hex.zip.
# Needs solidcraft-cli in PATH (or SOLIDCRAFT_CLI) and wasm-tools.
set -e
cd "$(dirname "$0")"
CLI="${SOLIDCRAFT_CLI:-solidcraft-cli}"
# Keeps the user's home folder out of the component
export RUSTFLAGS="--remap-path-prefix=$(cygpath -w "$HOME" 2>/dev/null || echo "$HOME")=home"
cargo build --release --target wasm32-unknown-unknown
wasm-tools component new target/wasm32-unknown-unknown/release/external_hex.wasm -o package/external-hex.wasm
"$CLI" plugin check package
"$CLI" plugin test package --require-cases
rm -f external-hex.zip
(cd package && "${SYSTEMROOT:-C:/Windows}/System32/tar.exe" -a -c -f ../external-hex.zip plugin.json external-hex.wasm icons)
