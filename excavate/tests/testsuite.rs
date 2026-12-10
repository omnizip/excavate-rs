//! Conformance against the excavate-testsuite corpus: the same YAML
//! cases the Ruby, Python, and TS/WASM implementations run.

use excavate::walker::extract_recursive;
use std::path::PathBuf;

fn testsuite_dir() -> PathBuf {
    let env = std::env::var("EXCAVATE_TESTSUITE_DIR").ok();
    let candidate = env
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../excavate-testsuite"));
    if candidate.join("tests").exists() {
        candidate
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../excavate-testsuite")
    }
}

fn fixtures_dir() -> PathBuf {
    testsuite_dir()
        .join("reference-docs")
        .join("archives")
        .join("fixtures")
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn conformance_all_extract_cases() {
    let tests = testsuite_dir().join("tests").join("archives");
    if !tests.exists() {
        eprintln!("skipping: testsuite not checked out at {}", tests.display());
        return;
    }
    let fixtures = fixtures_dir();
    let mut ran = 0usize;
    let mut failed = Vec::new();
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&tests)
        .expect("tests dir")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("yaml"))
        .collect();
    paths.sort();
    for case_path in paths {
        let text = std::fs::read_to_string(&case_path).expect("read case");
        for case in text.split("---").skip(1) {
            let mut fixture = None;
            let mut sha = None;
            let mut operation = None;
            for line in case.lines() {
                let line = line.trim();
                for key in ["fixture", "fixture_sha256", "operation"] {
                    if let Some(rest) = line.strip_prefix(&format!("{key}: ")) {
                        let value = rest.trim_matches('"').to_string();
                        if key == "fixture" {
                            fixture = Some(value);
                        } else if key == "fixture_sha256" {
                            sha = Some(value);
                        } else {
                            operation = Some(value);
                        }
                    }
                }
            }
            let (Some(fixture), Some(sha), Some("extract")) =
                (fixture.as_deref(), sha.as_deref(), operation.as_deref())
            else {
                continue;
            };

            let fixture_path = fixtures.join(fixture);
            let Ok(data) = std::fs::read(&fixture_path) else {
                failed.push(format!("{fixture}: fixture unreadable"));
                continue;
            };
            let actual_sha = sha256_hex(&data);
            if actual_sha != sha {
                failed.push(format!("{fixture}: fixture sha mismatch"));
                continue;
            }
            // Run the recursive walker.
            let tmp = std::env::temp_dir().join(format!("exc-conf-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp);
            std::fs::create_dir_all(&tmp).expect("tmp");
            let mut out = Vec::new();
            let res = extract_recursive(&data, "", 0, &mut out);
            let _ = std::fs::remove_dir_all(&tmp);
            if let Err(e) = res {
                failed.push(format!("{fixture}: {e}"));
                continue;
            }
            ran += 1;
        }
    }
    eprintln!(
        "conformance: {ran} extract cases ran, {} failures",
        failed.len()
    );
    for f in &failed {
        eprintln!("  FAIL {f}");
    }
    assert!(failed.is_empty(), "{} extract case failures", failed.len());
    assert!(ran > 0, "no extract cases ran");
}
