#!/usr/bin/env python3
"""Smoke test for the excavate-py extension. Run with the built
module importable (the script copies the cdylib next to itself):

    python3 scripts/python-smoke.py fixtures/hello.zip
"""

import pathlib
import shutil
import sys

ext = pathlib.Path(__file__).parent
built = [
    p
    for p in pathlib.Path(__file__).parent.parent.glob("target/debug/libexcavate_py.*")
    if p.suffix in (".dylib", ".so")
]
if built:
    # Python's import suffix is .so on both Linux and macOS.
    shutil.copy(built[0], ext / "excavate_py.so")
sys.path.insert(0, str(ext))
import excavate_py  # noqa: E402

data = pathlib.Path(sys.argv[1]).read_bytes()
assert excavate_py.detect(data) == "zip", "detect wrong"
files = excavate_py.extract(data, "hello.zip")
expected = [("hello.txt", b"hello\n"), ("dir/nested.txt", b"nested\n")]
assert files == expected, f"extract mismatch: {files}"
recursive = excavate_py.extract_recursive(data, "hello.zip")
assert recursive == expected, f"extract_recursive mismatch: {recursive}"
try:
    excavate_py.extract(b"plainly not an archive", "plain.txt")
    raise AssertionError("non-archive extraction did not raise")
except ValueError:
    # Ruby parity: the root of a non-archive is an UnknownArchive error.
    pass
print(f"python smoke: detect ok, {len(files)} files extracted, recursive ok, non-archive raises")
