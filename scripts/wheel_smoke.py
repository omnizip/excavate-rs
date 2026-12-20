#!/usr/bin/env python3
"""Smoke test for the installed `excavate` wheel (import name `excavate`).

Unlike scripts/python-smoke.py (which loads the raw cdylib built by
`cargo build` as `excavate_py`), this imports the packaged module from
an installed wheel and exercises it against fixtures/hello.zip:

    python3 scripts/wheel_smoke.py [path/to/hello.zip]
"""

import pathlib
import sys

import excavate

FIXTURE = (
    pathlib.Path(sys.argv[1])
    if len(sys.argv) > 1
    else pathlib.Path(__file__).resolve().parent.parent / "fixtures" / "hello.zip"
)

data = FIXTURE.read_bytes()

assert excavate.detect(data) == "zip", f"detect wrong: {excavate.detect(data)!r}"

files = excavate.extract(data, "hello.zip")
expected = [("hello.txt", b"hello\n"), ("dir/nested.txt", b"nested\n")]
got = [(path, bytes(content)) for path, content in files]
assert got == expected, f"extract mismatch: {got!r}"

print(
    f"wheel smoke ok: {excavate.__name__} from {excavate.__file__} "
    f"detected zip and extracted {len(got)} files"
)
