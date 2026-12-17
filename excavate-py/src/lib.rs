//! PyO3 binding: the excavate single-level extraction as a native
//! Python extension. `import excavate_py` exposes `detect(data)` and
//! `extract(data, source_name)` — extract returns a list of
//! `(path, bytes)` pairs one level deep (nested archive entries stay
//! raw leaf files, matching the Ruby excavate `extract` flow).

use excavate::walker::{extract_once, extract_recursive as extract_recursive_files};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyBytes;

fn error(err: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(err.to_string())
}

/// The archive format of `data` (e.g. `"zip"`), or `None`.
#[pyfunction]
fn detect(data: &[u8]) -> Option<&'static str> {
    excavate::detect_bytes(data)
}

/// Extract `data` (whose file name is `source_name`) once, returning
/// `[(path, content)]` pairs.
#[pyfunction]
fn extract(py: Python<'_>, data: &[u8], source_name: &str) -> PyResult<Vec<(String, Py<PyAny>)>> {
    let mut out = Vec::new();
    extract_once(data, source_name, 0, &mut out).map_err(error)?;
    Ok(out
        .into_iter()
        .map(|f| (f.path, PyBytes::new(py, &f.content).into()))
        .collect())
}

/// Extract `data` recursively: nested archives are expanded in place,
/// with their contents placed under a path named after the archive.
#[pyfunction]
fn extract_recursive(
    py: Python<'_>,
    data: &[u8],
    source_name: &str,
) -> PyResult<Vec<(String, Py<PyAny>)>> {
    let out = extract_recursive_files(data, source_name).map_err(error)?;
    Ok(out
        .into_iter()
        .map(|f| (f.path, PyBytes::new(py, &f.content).into()))
        .collect())
}

/// excavate: single-level nested-archive extraction.
#[pymodule]
fn excavate_py(m: &Bound<'_, PyModule>) -> PyResult<()> {
    module_impl(m)
}

/// The maturin-packaged module name (excavate._native).
#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    module_impl(m)
}

fn module_impl(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(detect, m)?)?;
    m.add_function(wrap_pyfunction!(extract, m)?)?;
    m.add_function(wrap_pyfunction!(extract_recursive, m)?)?;
    Ok(())
}
