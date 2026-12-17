//! wasm-bindgen binding: the excavate single-level extraction for
//! JS/TS.
//!
//! ```js
//! import init, { detect, extract } from "excavate-wasm";
//! await init();
//! const files = extract(bytes, "hello.zip"); // [[path, Uint8Array], ...]
//! ```

use excavate::walker::{extract_once, extract_recursive as extract_recursive_files};
use wasm_bindgen::prelude::*;

/// The archive format of `data` (e.g. `"zip"`), or `undefined`.
#[wasm_bindgen]
pub fn detect(data: &[u8]) -> Option<&'static str> {
    excavate::detect_bytes(data)
}

/// One extracted file: the `/`-separated path and its decoded bytes.
#[wasm_bindgen(getter_with_clone)]
pub struct WasmExtracted {
    pub path: String,
    content: Vec<u8>,
}

#[wasm_bindgen]
impl WasmExtracted {
    /// The decoded content.
    #[wasm_bindgen(getter)]
    pub fn content(&self) -> Vec<u8> {
        self.content.clone()
    }
}

/// Extract `data` (whose file name is `source_name`) once; nested
/// archive entries stay raw leaf files.
#[wasm_bindgen]
pub fn extract(data: &[u8], source_name: &str) -> Result<Vec<WasmExtracted>, JsValue> {
    let mut out = Vec::new();
    extract_once(data, source_name, 0, &mut out).map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(out
        .into_iter()
        .map(|f| WasmExtracted {
            path: f.path,
            content: f.content,
        })
        .collect())
}

/// Extract `data` recursively: nested archives are expanded in place,
/// with their contents placed under a path named after the archive.
#[wasm_bindgen]
pub fn extract_recursive(data: &[u8], source_name: &str) -> Result<Vec<WasmExtracted>, JsValue> {
    let out = extract_recursive_files(data, source_name)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(out
        .into_iter()
        .map(|f| WasmExtracted {
            path: f.path,
            content: f.content,
        })
        .collect())
}
