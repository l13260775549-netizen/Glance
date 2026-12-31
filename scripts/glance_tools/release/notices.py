"""Update the distribution's license index after changing Cargo.lock."""
import json
import subprocess
from pathlib import Path

from .. import PROJECT as root

assets = root / "assets"

header = """Glance | Third-party components

The following includes source, build-time and target-specific dependencies
from Cargo.lock. Some packages will not be present in every binary.
Numbers reference the texts below. Identical texts appear once.
Crate sources: https://crates.io/crates/<crate-name>/<version>
Rust library: https://doc.rust-lang.org/stable/COPYRIGHT-library.html
SQLite (public domain): https://sqlite.org/copyright.html
Glance UI Fallback is a renamed subset of Noto Sans SC. See OFL.txt.
"""

def notices(folder):
    prefixes = ("license", "licence", "unlicense", "copying", "copyright", "notice")
    return [p for p in sorted(folder.iterdir()) if p.is_file() and p.name.lower().startswith(prefixes)]


def index_for(crates):
    folders = {p["name"]: Path(p["manifest_path"]).parent for p in crates}
    texts = {}
    index = []

    def include(title, paths):
        refs = []
        for f in paths:
            text = f.read_text(encoding="utf8").strip()
            ref = texts.setdefault(text, len(texts) + 1)
            refs.append(f"[{ref}]")
        if not refs:
            raise ValueError(f"No notices for {title}")
        index.append(title + "   " + " ".join(refs))

    for c in sorted(crates, key=lambda p: (p["name"], p["version"])):
        name = c["name"]
        folder = Path(c["manifest_path"]).parent
        files = notices(folder)
        if name.startswith("winapi-"):
            files = notices(folders["winapi"])
        if name == "r-efi":
            files = [folder / "AUTHORS"]
        if name.startswith("objc2-core-") and not files:
            files = [folders["winapi"] / "LICENSE-APACHE"]
        if name == "malloc_buf":
            files = [assets / "licenses/malloc_buf-MIT.txt"]
        include(f"{name} {c['version']} ({c['license']})", files)
    include("Windows GNU build / mingw-w64", [assets / "licenses/mingw-COPYING.txt"])
    include("Windows GNU build / LLVM libunwind", [assets / "licenses/LLVM-unwind.txt"])
    include("Rust standard library contributors (Apache-2.0 OR MIT)",
            [folders["winapi"] / "LICENSE-APACHE"])
    parts = [header, *index]
    parts.extend(f"\n======== [{ref}] ========\n\n{text}\n" for text, ref in texts.items())
    return "\n".join(parts), len(texts)


def main():
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=root))
    crates = [c for c in metadata["packages"] if c["source"]]
    content, count = index_for(crates)
    (assets / "THIRD-PARTY-NOTICES.txt").write_text(content, encoding="utf8")
    print(f"{len(crates)} packages, {count} unique notices.")
