#!/usr/bin/env python3
"""Writes the licenses of the Rust crates in the applications, which show them.

Run it after dependencies have changed: python3 apps/acknowledgements.py
"""

import json
import subprocess
from pathlib import Path
from typing import Any, Dict, List, Set, Tuple

class Acknowledgements:
    ROOT: Path = Path(__file__).resolve().parent.parent
    # Each application's library, a target it is built for, and where its text goes.
    TARGETS: Dict[str, List[str]] = {
        "rcqr-ffi": ["aarch64-apple-ios", "apps/ios/RCQR/Acknowledgements.txt"],
        "rcqr-jni": ["aarch64-linux-android", "apps/android/app/src/main/res/raw/acknowledgements.txt"],
    }

    @classmethod
    def run(cls, *arguments: str) -> str:
        command = ["cargo", *arguments]
        return subprocess.run(command, cwd=cls.ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout

    @classmethod
    def crates(cls, name: str, target: str) -> List[Dict[str, Any]]:
        """The published crates that `name` contains: neither those for builds nor macros."""
        tree = cls.run("tree", "--locked", "--package", name, "--target", target, "--edges", "normal,no-proc-macro",
                       "--prefix", "none", "--format", "{p}")
        used: Set[Tuple[str, str]] = set()
        for line in tree.splitlines():
            crate, version = line.split()[:2]
            used.add((crate, version[1:]))
        metadata = json.loads(cls.run("metadata", "--format-version", "1", "--locked"))
        packages = [p for p in metadata["packages"] if p["source"] and (p["name"], p["version"]) in used]
        return sorted(packages, key=lambda package: package["name"])

    @classmethod
    def text(cls, crate: Dict[str, Any]) -> str:
        folder = Path(crate["manifest_path"]).parent
        files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(("LICEN", "COPYING", "COPYRIGHT")))
        # With a choice between licenses, MIT is the one that is used.
        if "MIT" in crate["license"]:
            files = [f for f in files if "APACHE" not in f.name.upper()] or files
        title = f"{crate['name']} {crate['version']} ({crate['license']})"
        texts = [f.read_text(encoding="utf-8").strip() for f in files]
        if not texts:
            if "MIT" not in crate["license"]:
                raise SystemExit(f"{crate['name']} has no license file")
            # The crate only names its license.
            holders = ", ".join(crate["authors"]) or f"the authors of {crate['name']}"
            license_text = (cls.ROOT / "LICENSE").read_text(encoding="utf-8")
            permission = license_text[license_text.index("Permission is hereby granted"):].strip()
            texts = [f"MIT License\n\nCopyright (c) {holders}\n\n{permission}"]
        return "\n\n".join([title, *texts])

    @classmethod
    def write(cls) -> None:
        separator = "\n\n" + "-" * 40 + "\n\n"
        for name, (target, path) in cls.TARGETS.items():
            crates = cls.crates(name, target)
            out = cls.ROOT / path
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_text(separator.join(map(cls.text, crates)) + "\n", encoding="utf-8")
            print(path, len(crates))

if __name__ == "__main__":
    Acknowledgements.write()
