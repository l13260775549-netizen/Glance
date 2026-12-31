"""Create public source/Windows ZIPs and normalize macOS UTF-8 flags."""
from pathlib import Path
import struct
import sys
from zipfile import ZIP_DEFLATED, ZipFile

from .. import PROJECT, version

# Only project inputs and public docs. Never include profiles or test data.
SOURCE_FILES = ("Cargo.toml", "Cargo.lock", "build.rs", "README.md", "README.en.md",
                "LICENSE", ".gitignore", "CHANGELOG.md", "SECURITY.md", "PRIVACY.md",
                "CODE_SIGNING.md", "docs/START-HERE.html")
SOURCE_PATTERNS = (
    "src/**/*.rs", "examples/*.rs", "docs/*.md", "docs/media/*.png", "docs/media/*.gif",
    "scripts/*.swift", "scripts/*.py", "scripts/glance_tools/**/*.py", "scripts/*.cjs", "scripts/*.ps1", "scripts/*.sh",
    "scripts/fixtures/*", "scripts/zig/x86_64-w64-mingw32-*", ".github/workflows/*.yml",
    "assets/*.icns", "assets/*.ico", "assets/*.png", "assets/*.ttf", "assets/*.manifest",
    "assets/*.plist", "assets/*.lproj/InfoPlist.strings", "assets/*.txt", "assets/licenses/*.txt",
)
REQUIRED = {
    "src/main.rs", "src/shared/i18n.rs", "src/tests/mod.rs", "src/tests/languages.rs",
    "src/infrastructure/platform/win/mod.rs", "src/infrastructure/platform/mac/mod.rs",
    "scripts/glance_tools/runtime.py", "scripts/glance_tools/hooks/integration.py",
    "scripts/check-game-mode.py", "scripts/glance_tools/game_mode/windows.py",
    "scripts/glance_tools/game_mode/__init__.py", "scripts/fixtures/fullscreen.swift",
    "src/features/game_mode/mod.rs", "src/presentation/draw/notice.rs",
    "scripts/fixtures/hook_host.rs", "scripts/glance_tools/release/archives.py",
    "docs/TEST-REPORT.md", "assets/GlanceWin.ttf", "assets/GlanceUI.ttf",
    "assets/OFL.txt", "assets/glance.png", "assets/glance-badge.png", "assets/Glance.icns",
    "assets/glance.ico", "docs/media/demo-zh.gif", "docs/media/demo-en.gif", "examples/app_icons.rs",
}


def source_zip(project, archive, prefix):
    files = [project / name for name in SOURCE_FILES]
    for pattern in SOURCE_PATTERNS:
        files.extend(project.glob(pattern))
    names = set()
    with ZipFile(archive, "w", compression=ZIP_DEFLATED, compresslevel=9) as z:
        for file in sorted(files):
            assert file.is_file() and not file.is_symlink()
            name = file.relative_to(project).as_posix()
            assert name not in names
            names.add(name)
            if len(str(Path.home())) > 5:
                assert str(Path.home()).encode() not in file.read_bytes(), name
            z.write(file, f"{prefix}/{name}")

    with ZipFile(archive) as z:
        assert not z.testzip()
        assert REQUIRED <= names, sorted(REQUIRED - names)
        assert {f"assets/{lang}.lproj/InfoPlist.strings"
                for lang in ("zh-Hans", "en", "ja", "de")} <= names
        assert {f"docs/Guide-{lang}.md" for lang in ("en", "ja", "de")} <= names
    return len(names)


def bundle_source():
    tag = version()
    out = PROJECT / "outputs"
    out.mkdir(exist_ok=True)
    archive = out / f"Glance-source-{tag}.zip"
    count = source_zip(PROJECT, archive, f"Glance-{tag}")
    print(f"{archive.name}: {count} files / {archive.stat().st_size} bytes")


def bundle_windows():
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "outputs")
    exe = out / "Glance.exe"
    assert exe.read_bytes()[:2] == b"MZ"
    with ZipFile(out / "Glance-Windows-x64.zip", "w", compression=ZIP_DEFLATED, compresslevel=9) as z:
        for entry in (exe, PROJECT / "LICENSE", PROJECT / "docs/使用说明.md", PROJECT / "docs/START-HERE.html",
                      *sorted((PROJECT / "docs").glob("Guide-*.md")),
                      PROJECT / "assets/THIRD-PARTY-NOTICES.txt", PROJECT / "assets/OFL.txt"):
            z.write(entry, "Glance/" + entry.name)
    with ZipFile(out / "Glance-Windows-x64.zip") as z:
        assert z.testzip() is None


def normalize_utf8(path):
    """Change only local and central ZIP header flags omitted by some versions of ditto."""
    data = bytearray(path.read_bytes())
    changed = 0
    with ZipFile(path) as z:
        cursor = z.start_dir
        for item in z.infolist():
            local = item.header_offset
            assert data[cursor:cursor + 4] == b'PK\x01\x02'
            assert data[local:local + 4] == b'PK\x03\x04'
            name_len, extra, comment = struct.unpack_from('<HHH', data, cursor + 28)
            name = data[cursor + 46:cursor + 46 + name_len]
            assert name == data[local + 30:local + 30 + name_len]
            if not name.isascii() and not (item.flag_bits & 0x800):
                name.decode('utf-8', 'strict')
                for offset in (local + 6, cursor + 8):
                    flags, = struct.unpack_from('<H', data, offset)
                    struct.pack_into('<H', data, offset, flags | 0x800)
                changed += 1
            cursor += 46 + name_len + extra + comment

    if changed:
        temp = path.with_suffix(".utf8.zip.tmp")
        temp.write_bytes(data)
        with ZipFile(temp) as z:
            assert z.testzip() is None
        temp.replace(path)
    return changed


def zip_utf8():
    changed = normalize_utf8(Path(sys.argv[1]))
    print(f"UTF-8 filename flags updated for {changed} entries.")
