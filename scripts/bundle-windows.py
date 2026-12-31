"""Package the Windows build from a Mac/Linux cross-compile host."""
import sys
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

root = Path(__file__).resolve().parents[1]
out = Path(sys.argv[1] if len(sys.argv)>1 else "outputs")
exe = out / "Glance.exe"
assert exe.read_bytes()[:2] == b"MZ"
with ZipFile(out/"Glance-Windows-x64.zip","w",compression=ZIP_DEFLATED,compresslevel=9) as z:
    for entry in (exe, root/"LICENSE", root/"docs/使用说明.md", *sorted((root/"docs").glob("Guide-*.md")),
                  root/"assets/THIRD-PARTY-NOTICES.txt",
                  root/"assets/OFL.txt"):
        z.write(entry, "Glance/"+entry.name)
    assert z.testzip() is None
