"""Glance developer tools. Module imports never start Glance or touch profiles."""
from pathlib import Path
import re

SCRIPTS = Path(__file__).resolve().parent.parent
PROJECT = SCRIPTS.parent


def version():
    manifest = (PROJECT / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version = "([^"]+)"', manifest, re.MULTILINE).group(1)
