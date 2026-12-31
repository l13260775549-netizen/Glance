"""Exercise the shipped language picker with demo tasks and a temporary profile."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import sys

from .runtime import Glance, workspace


locales = ("zh", "en", "ja", "de")
views = ("idle", "hover", "one", "three", "platforms", "platforms-list", "six", "vertical", "list", "long", "small",
         "large", "finishing", "done", "mixed", "many", "settings", "avatar", "offline", "link")


def png_signature(file):
    data = file.read_bytes()
    assert data.startswith(b"\x89PNG\r\n\x1a\n") and b"IEND" in data[-16:], file.name
    width, height = struct.unpack_from(">II", data, 16)
    assert width and height, file.name
    return width, height, hashlib.sha256(data).hexdigest()


def rendered(app, folder, env, *flags):
    app.run("--render", app.native(folder), *flags, env=env, check=True, capture_output=True, timeout=55)
    result = {}
    for name in views:
        for theme in ("", "dark"):
            result[name, theme] = png_signature(folder / theme / (name + ".png"))
        assert result[name, ""][:2] == result[name, "dark"][:2], name
        assert result[name, ""][2] != result[name, "dark"][2], name
    return result


def check_images(app, root, env):
    all_views = {lang: rendered(app, root / lang, env, "--lang", lang) for lang in locales}
    for scene in ("settings", "avatar", "list", "hover", "done", "link", "offline"):
        for theme in ("", "dark"):
            rows = [data[scene, theme] for data in all_views.values()]
            assert len({row[:2] for row in rows}) == 1, scene
            assert len({row[2] for row in rows}) == 4, scene
    # The collapsed, text-free capsule must not change with the language.
    for theme in ("", "dark"):
        assert len({data["idle", theme] for data in all_views.values()}) == 1
    return all_views


def check_system_languages(app, root, env, all_views):
    system_checks = {}
    if sys.platform == "darwin" and app.binary.suffix.lower() != ".exe":
        # NSUserDefaults argument-domain overrides exist only in each child.
        for order, expected in [("zh-Hans-CN", "zh"), ("en-GB", "en"), ("ja-JP", "ja"),
                                ("de-AT", "de"), ("fr-CA,de-DE", "de"), ("es-ES", "en")]:
            actual = rendered(app, root / order, env, "-AppleLanguages", "(" + order + ")")
            assert actual == all_views[expected], (order, expected)
            system_checks[order] = expected
    return system_checks


def check_windows(app, root, env):
    windows = {}
    for lang in locales:
        directory = root / ("native-" + lang)
        report = root / (lang + ".json")
        app.run("--smoke", "--lang", lang,
            env=dict(env, ISLAND_SMOKE_DIR=app.native(directory), ISLAND_SMOKE_REPORT=app.native(report)),
            check=True, capture_output=True, timeout=55)
        result = json.loads(report.read_text(encoding="utf-8"))
        assert result["lang"] == lang and result["cjk"]
        assert result["native_surfaces"] == result["expected"] == 12
        assert result["focus_hits"] == 0 and result["focus_samples"] > 0
        for i in range(1, 13):
            width, height, _ = png_signature(directory / f"native-{i:02}.png")
            if i == 1:
                assert width > 2 * height, "expected horizontal idle capsule"
            if i == 12:
                assert height > 2 * width, "expected vertical idle capsule"
        windows[lang] = result["native_surfaces"]
    return windows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--native", action="store_true", help="also verify 12 native window states in each language")
    args = parser.parse_args()
    wine = os.environ.get("ISLAND_WINE") if args.binary.resolve().suffix.lower() == ".exe" else None
    app = Glance(args.binary, wine=wine, strict=True)
    with workspace("languages") as root:
        env = app.environment(root / "empty", root / "isolated")
        views_by_lang = check_images(app, root, env)
        system_checks = check_system_languages(app, root, env, views_by_lang)
        windows = check_windows(app, root, env) if args.native else {}
        assert not (root / "isolated" / "settings.json").exists()
        print(json.dumps(dict(languages=locales, screens=sum(map(len, views_by_lang.values())),
                              system_checks=system_checks, native_windows=windows, result="pass")))
