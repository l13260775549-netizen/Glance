#!/usr/bin/env python3
"""Bundle only project inputs and public docs. Never include profiles or test data."""
from pathlib import Path
import re
from zipfile import ZipFile, ZIP_DEFLATED

project=Path(__file__).resolve().parents[1]
version=re.search(r'^version = "([^"]+)"', (project/'Cargo.toml').read_text(),re.M).group(1)
top=f"Glance-{version}"
out=project/'outputs'
out.mkdir(exist_ok=True)
archive=out/f"Glance-source-{version}.zip"
files=[project/f for f in ['Cargo.toml','Cargo.lock','build.rs','README.md','README.en.md','LICENSE','.gitignore']]
for pattern in ['src/**/*.rs','examples/*.rs','docs/*.md','docs/media/*.png','docs/media/*.gif','scripts/*.swift','scripts/*.py','scripts/*.cjs','scripts/*.ps1',
                'scripts/*.sh','scripts/fixtures/*','scripts/zig/x86_64-w64-mingw32-*','.github/workflows/*.yml',
                'assets/*.icns','assets/*.ico','assets/*.png','assets/*.ttf',
                'assets/*.manifest','assets/*.plist','assets/*.lproj/InfoPlist.strings',
                'assets/*.txt','assets/licenses/*.txt']:
    files.extend(project.glob(pattern))
names=set()
with ZipFile(archive,'w',ZIP_DEFLATED,compresslevel=9) as z:
    for f in sorted(files):
        assert f.is_file() and not f.is_symlink()
        name=f.relative_to(project).as_posix()
        assert name not in names
        names.add(name)
        if len(str(Path.home())) > 5:
            assert str(Path.home()).encode() not in f.read_bytes(), name
        z.write(f,f"{top}/{name}")
with ZipFile(archive) as z:
    assert not z.testzip()
    assert {'src/main.rs','src/i18n.rs','src/tests/languages.rs','src/platform/win.rs','src/platform/mac.rs','docs/TEST-REPORT.md',
            'assets/GlanceWin.ttf','assets/GlanceUI.ttf','assets/OFL.txt','assets/glance.png','assets/glance-badge.png','assets/Glance.icns','assets/glance.ico','docs/media/demo-zh.gif','docs/media/demo-en.gif','examples/app_icons.rs'} <= names
    assert {f'assets/{lang}.lproj/InfoPlist.strings' for lang in ('zh-Hans','en','ja','de')} <= names
    assert {f'docs/Guide-{lang}.md' for lang in ('en','ja','de')} <= names
print(f"{archive.name}: {len(names)} files / {archive.stat().st_size} bytes")
