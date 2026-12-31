"""Build a read-only Finder disk image using only tools shipped with macOS."""
from pathlib import Path
import os
import shutil
import subprocess
import sys

from .. import PROJECT
from ..runtime import workspace

IMAGE = "Glance-macOS-Universal.dmg"
GUIDE = "START-HERE.html"


def build_image(out):
    if sys.platform != "darwin":
        raise SystemExit("Creating a DMG requires macOS")
    with workspace("image") as temp:
        folder = temp / "Glance"
        folder.mkdir()
        # Copy the already signed bundle. Never write to the signed Resources.
        subprocess.run(["ditto", "--norsrc", "--noextattr", "--noacl",
                        out / "Glance.app", folder / "Glance.app"], check=True)
        (folder / "Applications").symlink_to("/Applications", target_is_directory=True)
        shutil.copyfile(PROJECT / "docs" / GUIDE, folder / GUIDE)
        subprocess.run(["hdiutil", "create", "-volname", "Glance", "-fs", "HFS+",
                        "-format", "UDZO", "-srcfolder", folder, temp / IMAGE], check=True)
        shutil.copyfile(temp / IMAGE, out / IMAGE)


def verify_image(out):
    """Check the bytes actually delivered to Finder, including the drag target."""
    image = out / IMAGE
    subprocess.run(["hdiutil", "verify", image], check=True)
    with workspace("mount") as temp:
        mount = temp / "disk"
        mount.mkdir()
        subprocess.run(["hdiutil", "attach", "-readonly", "-nobrowse", "-noautoopen",
                        "-mountpoint", mount, image], check=True)
        try:
            app = mount / "Glance.app"
            assert not app.is_symlink() and app.is_dir()
            assert os.readlink(mount / "Applications") == "/Applications"
            assert (mount / GUIDE).read_bytes() == (PROJECT / "docs" / GUIDE).read_bytes()
            subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
            executable = "Contents/MacOS/Glance"
            assert os.access(app / executable, os.X_OK)
            assert (app / executable).read_bytes() == (out / "Glance.app" / executable).read_bytes()
            subprocess.run(["lipo", app / executable, "-verify_arch", "arm64", "x86_64"], check=True)
        finally:
            subprocess.run(["hdiutil", "detach", mount], check=True)


if __name__ == "__main__":
    build_image(Path(sys.argv[1]).resolve())
