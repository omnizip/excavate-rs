#!/usr/bin/env bash
# Build the wasm-bindgen npm package (@omnizip/excavate) into ./wasm.
#
# Used by .github/workflows/npm.yml and for the one-time local bootstrap
# publish (npm trusted publishing cannot create a package that does not
# exist yet):
#   bash scripts/build-npm-package.sh
#   (cd wasm && npm publish --access public)
set -euo pipefail
cd "$(dirname "$0")/.."

rm -rf wasm
wasm-pack build excavate-wasm --target web --scope omnizip --out-dir ../wasm --release
cd wasm

node -e "
const fs = require('fs');
const pkg = JSON.parse(fs.readFileSync('package.json', 'utf8'));
pkg.name = '@omnizip/excavate';
pkg.description = 'excavate — single-level nested-archive extraction (zip/tar/gzip/xz/cpio/rpm/xar/OLE/CAB/7z) — WebAssembly bindings';
pkg.repository = { type: 'git', url: 'https://github.com/omnizip/excavate-rs' };
pkg.keywords = ['archive', 'extraction', 'zip', 'tar', 'wasm', 'rust'];
pkg.license = 'MIT OR Apache-2.0';
pkg.files = ['excavate_wasm_bg.wasm', 'excavate_wasm_bg.wasm.d.ts', 'excavate_wasm.js', 'excavate_wasm.d.ts', 'README.md'];
delete pkg.main;
pkg.module = 'excavate_wasm.js';
pkg.types = 'excavate_wasm.d.ts';
pkg.exports = {
  '.': { types: './excavate_wasm.d.ts', default: './excavate_wasm.js' },
  './package.json': './package.json',
};
fs.writeFileSync('package.json', JSON.stringify(pkg, null, 2) + '\n');
"

# The README ships as a committed template (backtick-safe outside node -e).
cp ../tools/wasm-README.md README.md
