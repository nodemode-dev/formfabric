"""Installs a form3d data pack the user asks for into the data folder, checked against the record in native/.

  python3 setup/form3d_packs.py NAME [--archive PATH]

NAME is bodies, motion, basemeshes (Blender Studio's bodies), groom (hair, brows and lashes) or poses.

The pack goes to <data folder>/packs/form3d-<name>-<version>/ (the data folder is FORMFABRIC_DATA_DIR, else
~/Formfabric), where the engine finds it. --archive (or FORM3D_BODIES_ARCHIVE, FORM3D_MOTION_ARCHIVE and so on) uses a local copy of the archive
instead of the download; it is still checked against the record's SHA-256.
"""

import os
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(REPO, "backend"))

from pathlib import Path  # noqa: E402

from app.services import packs  # noqa: E402


def main(argv: list[str]) -> int:
    if not argv or argv[0] in ("-h", "--help", "help"):
        print(__doc__.strip())
        return 0
    name = argv[0]
    archive = None
    if len(argv) >= 3 and argv[1] == "--archive":
        archive = Path(argv[2])
    try:
        into = packs.install(name, archive)
    except (OSError, ValueError) as exc:
        print(f"[formfabric] error: {exc}", file=sys.stderr)
        return 1
    print(f"[formfabric] {name} pack in {into}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
