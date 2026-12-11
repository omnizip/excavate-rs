"""Single-level nested-archive extraction backed by the Rust engine."""

from excavate._native import detect, extract  # noqa: F401

__all__ = ["detect", "extract"]
