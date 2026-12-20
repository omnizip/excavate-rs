# @omnizip/excavate-wasm

excavate — single-level nested-archive extraction (zip, tar, gzip, xz,
cpio, rpm, xar, OLE, CAB, 7z) compiled to WebAssembly for JS/TS.

## Browser

```js
import init, { detect, extract } from "@omnizip/excavate-wasm";

await init(); // fetches excavate_wasm_bg.wasm next to the module
const format = detect(bytes); // "zip" or undefined
const files = extract(bytes, "hello.zip"); // WasmExtracted[]
for (const file of files) {
  console.log(file.path, file.content); // [path, Uint8Array]
}
```

## Node

Node's fetch does not serve package-relative paths, so read the wasm
bytes and pass them to `initSync`:

```js
import { initSync, detect, extract } from "@omnizip/excavate-wasm";
import { readFileSync } from "node:fs";

initSync({
  module: readFileSync("node_modules/@omnizip/excavate-wasm/excavate_wasm_bg.wasm"),
});

const files = extract(new Uint8Array(buffer), "hello.zip");
```

## API

- `detect(data: Uint8Array): string | undefined` — archive format of
  `data` (e.g. `"zip"`).
- `extract(data: Uint8Array, sourceName: string): WasmExtracted[]` —
  extract one level; nested archive entries stay raw leaf files.
- `extract_recursive(data: Uint8Array, sourceName: string): WasmExtracted[]` —
  expand nested archives in place, under a path named after the archive.
- `WasmExtracted` — `{ path: string, content: Uint8Array }`.

The async bootstrap is the package default export
(`__wbg_init(module_or_path?)`); `initSync({ module })` installs
preloaded bytes or a `WebAssembly.Module` synchronously.
