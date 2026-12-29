#!/usr/bin/env python3
"""Write THIRD_PARTY.md, or with --check fail if it is out of date.

What goes into the WebAssembly module is read from the module itself: it is
built in release mode and the crate of every symbol is collected, so the parts
of the Rust standard library that are linked in show up as well as the crates
of Cargo.lock. Needs cargo and the wasm32-unknown-unknown target.
"""

import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "THIRD_PARTY.md"
TARGET = "wasm32-unknown-unknown"

# Crates that ship with the Rust toolchain: licence and copyright notice, as in
# share/doc/rust/COPYRIGHT-library.html of the toolchain.
RUST_PROJECT = ("MIT OR Apache-2.0", "Copyright (c) The Rust Project Developers")
TOOLCHAIN = {
    "std": RUST_PROJECT,
    "core": RUST_PROJECT,
    "alloc": RUST_PROJECT,
    "panic_abort": RUST_PROJECT,
    "compiler_builtins": (
        "MIT AND Apache-2.0 WITH LLVM-exception AND (MIT OR Apache-2.0)",
        "Copyright (c) The Rust Project Developers; 2003-2019 University of Illinois",
    ),
    "dlmalloc": ("MIT OR Apache-2.0", "Copyright (c) 2014 Alex Crichton"),
    "hashbrown": ("MIT OR Apache-2.0", "Copyright (c) 2016 Amanieu d'Antras"),
    "rustc_demangle": ("MIT OR Apache-2.0", "Copyright (c) 2014 Alex Crichton"),
}
# Linked into any wasm32-unknown-unknown module, even when inlining leaves no
# symbol of theirs behind.
ALWAYS = {"std", "core", "alloc", "compiler_builtins", "dlmalloc"}

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def run(*command):
    return subprocess.run(command, cwd=ROOT, check=True, capture_output=True, encoding="utf-8").stdout


def crates_in_module(path):
    """Crate names found in the v0-mangled symbols of a module."""
    data = path.read_bytes()
    found = set()
    for match in re.finditer(rb"Cs[0-9a-zA-Z]+_(\d+)_?", data):
        length = int(match.group(1))
        name = data[match.end() : match.end() + length]
        found.add(name.decode("ascii", "replace"))
    found.discard("__rustc")
    return found


def cargo_packages():
    metadata = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))
    external = {p["name"]: p for p in metadata["packages"] if p["source"]}
    local = {p["name"].replace("-", "_") for p in metadata["packages"] if not p["source"]}
    return external, local, pathlib.Path(metadata["target_directory"])


def module_section(external, local, target):
    run("cargo", "build", "--release", "--locked", "-p", "suelovivo-bindings",
        "--lib", "--target", TARGET)
    linked = crates_in_module(target / TARGET / "release" / "suelovivo_bindings.wasm")
    if "suelovivo_bindings" not in linked:
        sys.exit("the module carries no symbol names, so its contents cannot be listed")
    tree = run("cargo", "tree", "--locked", "-p", "suelovivo-bindings", "--target", TARGET,
               "-e", "normal", "--prefix", "none", "-f", "{p}")
    declared = {line.split()[0] for line in tree.splitlines() if line}
    names = {n.replace("-", "_") for n in external if n in declared}
    names |= (linked | ALWAYS) - local

    rows = []
    for name in sorted(names):
        package = external.get(name) or external.get(name.replace("_", "-"))
        if name in TOOLCHAIN:
            licence, notice = TOOLCHAIN[name]
            origin = "Rust toolchain"
        elif package:
            licence = package["license"]
            notice = "; ".join(package["authors"]) or "see the crate"
            origin = f"crates.io {package['version']}"
        else:
            sys.exit(f"unknown crate in the module: {name}")
        rows.append(f"| `{name}` | {origin} | {licence} | {notice} |")
    return "\n".join(rows)


def rust_section(external):
    return "\n".join(
        f"| `{p['name']}` | {p['version']} | {p['license']} |"
        for _, p in sorted(external.items())
    )


def npm_section():
    lock = json.loads((ROOT / "web" / "package-lock.json").read_text(encoding="utf-8"))["packages"]
    by_licence = {}
    for path, package in lock.items():
        if path:
            name = path.rpartition("node_modules/")[2]
            by_licence.setdefault(package["license"], set()).add(f"{name} {package['version']}")
    return "\n".join(
        f"- **{licence}:** {', '.join(sorted(names))}"
        for licence, names in sorted(by_licence.items())
    )


def data_section():
    text = (ROOT / "DATA.md").read_text(encoding="utf-8")
    rows = [
        line for line in text.splitlines()
        if line.startswith("| `") and "written here" not in line and "synthetic:" not in line
    ]
    notices = "\n".join(line for line in text.splitlines() if line.startswith(">") or not line)
    quotes = [block for block in re.split(r"\n{2,}", notices.strip()) if block.startswith(">")]
    header = "| File | Origin | Date | Licence | Redistribute | Attribution |\n|---|---|---|---|---|---|"
    return "\n".join([header, *rows]), "\n\n".join(quotes)


def document():
    external, local, target = cargo_packages()
    files, quotes = data_section()
    return f"""# Third-party software and data

Generated by `scripts/third_party.py`. Do not edit by hand.

## Inside the WebAssembly module

Third-party code that the site sends to the browser. The project's own crates,
including the vendored `terreno` ones, are under the MIT licence in `LICENSE`.

| Crate | From | Licence | Notice |
|---|---|---|---|
{module_section(external, local, target)}

`core` carries tables derived from Unicode data, Copyright (c) 1991-2024
Unicode, Inc., under the [Unicode-3.0 licence](https://www.unicode.org/license.txt).

Where a crate offers MIT, it is used under MIT:

```text
{MIT}
```

## Rust crates used by any program or test here

| Crate | Version | Licence |
|---|---|---|
{rust_section(external)}

## Web build tools

Used to build and check the site, from `web/package-lock.json`.

{npm_section()}

The built script also carries a few lines of Vite itself, its module preload
helper: MIT, Copyright (c) 2019-present, VoidZero Inc. and Vite contributors.

## Data

Third-party files stored in the repository. Every file, and every source the
code downloads at run time, is described in `DATA.md`.

{files}

Notices required when publishing results derived from the sources in `DATA.md`:

{quotes}
"""


def main():
    text = document()
    if sys.argv[1:] == ["--check"]:
        if not OUTPUT.exists() or OUTPUT.read_text(encoding="utf-8") != text:
            sys.exit("THIRD_PARTY.md is out of date: run scripts/third_party.py")
    elif sys.argv[1:]:
        sys.exit("usage: scripts/third_party.py [--check]")
    else:
        OUTPUT.write_text(text, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
