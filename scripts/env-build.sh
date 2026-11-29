#!/usr/bin/env bash
# Optional helper when system -dev packages are extracted under ~/.apk-reyiz-build-deps
PREFIX="${HOME}/.apk-reyiz-build-deps"
LINKDIR="${PREFIX}/link-libs"
export PKG_CONFIG_PATH="${PREFIX}/usr/lib/x86_64-linux-gnu/pkgconfig:${PREFIX}/usr/share/pkgconfig:${PKG_CONFIG_PATH:-}"
export LIBRARY_PATH="${LINKDIR}:/usr/lib/x86_64-linux-gnu:${LIBRARY_PATH:-}"
export RUSTFLAGS="-C link-arg=-L${LINKDIR} ${RUSTFLAGS:-}"
