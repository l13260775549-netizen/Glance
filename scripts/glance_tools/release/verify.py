"""Check the staged macOS and Windows distributions without launching either app."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import plistlib
import subprocess
import sys
from zipfile import ZipFile

from .. import PROJECT as root, version
from ..runtime import workspace
from .dmg import verify_image
from .windows import check_pe

names = {'zh-Hans':'余光', 'en':'Glance', 'ja':'Glance', 'de':'Glance'}


def run(*cmd):
    subprocess.run(list(map(str, cmd)), check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def contains_no_builder_path(data):
    for private in (str(root), str(Path.home())):
        if len(private) > 5:
            assert private.encode() not in data
            assert private.encode('utf-16le') not in data


def compare_files(z, name, original):
    assert z.read(name) == original.read_bytes(), name


def check_windows(out, docs, tag):
    win = out / "Glance.exe"
    contains_no_builder_path(win.read_bytes())
    result = check_pe(win, names, tag)
    with ZipFile(out / "Glance-Windows-x64.zip") as z:
        assert z.testzip() is None
        for item in [win, *docs]:
            compare_files(z, "Glance/" + item.name, item)
        assert len(z.namelist()) == len(docs) + 1
    return result


def check_mac(out, docs, languages, tag):
    app = out / "Glance.app"
    mac = app / "Contents/MacOS/Glance"
    maczip = out / "Glance-macOS-Universal.zip"
    contents = app / 'Contents'
    contains_no_builder_path(mac.read_bytes())
    plist = plistlib.loads((contents / 'Info.plist').read_bytes())
    assert plist['LSUIElement'] and plist['CFBundleExecutable'] == mac.name
    for key in ('CFBundleName', 'CFBundleDisplayName', 'CFBundleExecutable', 'CFBundleIconFile'):
        assert plist[key] == 'Glance', key
    assert plist['CFBundleIdentifier'] == 'local.island.codex-progress'
    assert plist['CFBundleShortVersionString'] == tag
    assert set(plist['CFBundleLocalizations']) == set(languages)
    assert (contents / 'Resources/Glance.icns').read_bytes() == (root / 'assets/Glance.icns').read_bytes()
    for item in docs:
        assert item.read_bytes() == (contents / 'Resources' / item.name).read_bytes()
    with ZipFile(maczip) as z:
        assert z.testzip() is None
        assert all(p.startswith('Glance.app/') and '/._' not in p for p in z.namelist())
        compare_files(z, 'Glance.app/Contents/MacOS/Glance', mac)
        compare_files(z, 'Glance.app/Contents/Resources/Glance.icns', root / 'assets/Glance.icns')
        compare_files(z, 'Glance.app/Contents/Info.plist', root / 'assets/Info.plist')
        for lang in languages:
            path = f'{lang}.lproj/InfoPlist.strings'
            original = root / 'assets' / path
            for key in ('CFBundleName', 'CFBundleDisplayName'):
                assert f'"{key}" = "{names[lang]}";' in original.read_text(), (lang, key)
            assert (contents / 'Resources' / path).read_bytes() == original.read_bytes()
            compare_files(z, 'Glance.app/Contents/Resources/' + path, original)
        for item in docs:
            compare_files(z, 'Glance.app/Contents/Resources/' + item.name, item)
    result = dict(executable_bytes=mac.stat().st_size, version=plist['CFBundleShortVersionString'])
    if sys.platform == 'darwin':
        run('lipo', mac, '-verify_arch', 'arm64', 'x86_64')
        run('codesign', '--verify', '--deep', '--strict', app)
        with workspace("unpack") as tmp:
            run('ditto', '-x', '-k', maczip, tmp)
            run('codesign', '--verify', '--deep', '--strict', Path(tmp) / app.name)
        verify_image(out)
        result.update(dmg_checked=True, universal=True, ad_hoc_signature_checked=True, extracted_signature_checked=True)
    return result


def main():
    if not __debug__:
        raise SystemExit("Run release checks with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path, default=root / 'outputs', nargs='?')
    platform = parser.add_mutually_exclusive_group()
    platform.add_argument('--windows-only', action='store_true', help='Check the Windows EXE and ZIP without a Mac build')
    platform.add_argument('--macos-only', action='store_true', help='Check the universal Mac app and ZIP without Windows')
    args = parser.parse_args()
    out = args.directory.resolve()
    tag = version()
    docs = [root / "LICENSE", root / "assets/OFL.txt", root / "assets/THIRD-PARTY-NOTICES.txt",
            root / "docs/使用说明.md", root / "docs/START-HERE.html"]
    docs.extend(root / "docs" / f"Guide-{lang}.md" for lang in ("en", "ja", "de"))
    result = dict(languages=tuple(names), localized_names=names)
    if not args.macos_only:
        result["windows"] = check_windows(out, docs, tag)
    if not args.windows_only:
        result["mac"] = check_mac(out, docs, result["languages"], tag)
    if not args.windows_only and not args.macos_only:
        files = ("Glance-macOS-Universal.dmg", "Glance-macOS-Universal.zip", "Glance-Windows-x64.zip", "Glance.exe")
        result["sha256"] = {name: sha256((out / name).read_bytes()).hexdigest() for name in files}
    print(json.dumps(result, indent=2))
