#!/bin/sh
# Compila el plugin de prueba y ejecuta las pruebas del módulo con él.
set -e
cd "$(dirname "$0")/fixtures/gain-plugin"
cargo build --release
LIB="$(pwd)/target/release/libmega_fx_test_gain.so"
cd ../../..
MEGA_FX_TEST_PLUGIN="$LIB" cargo test "$@"
