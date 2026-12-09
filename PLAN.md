# PLAN — excavate-rs: recursive nested-archive extraction in Rust

Depends on the cabriolet crate (CAB) and omnizip-msi (MSI databases) for
its extractors; ships its own zip/tar/xz/gzip/cpio/rpm/xar/7z paths or
wraps the omnizip-rs crates (decision recorded in omnizip-rs#748).

| Milestone | Days | Gate |
|---|---|---|
| M0 detection + error model | 0.5 (done) | signature unit tests |
| M1 extractors: zip, tar, gzip, xz (wrap omnizip crates) | 2–3 | differential vs Ruby excavate on its fixtures |
| M2 CAB + OLE/MSI extractors (via cabriolet / omnizip-msi) | 2–3 | Adobe FontPack + Office installers |
| M3 recursive walker: replace-with-contents, selection, nested-CAB fallback | 2–3 | multi_nested fixtures + Ruby differential |
| M4 bindings: magnus → pyo3 → wasm | 3–5 | Ruby gem smoke / PyPI wheel / npm |
| Total | ~2–3 weeks | |
