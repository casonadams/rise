"""Bundle the packaged game, local launcher and player guide."""

from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
GAME = ROOT / "dist/Rise"
ARCHIVE = GAME.parent / "Rise-local.zip"


def add_game(archive):
    for required in ["index.html", "manifest.webmanifest", "art/harbor.webp"]:
        if not (GAME / required).is_file():
            raise FileNotFoundError(f"Missing {required}. Run mise run web first.")
    for path in sorted(GAME.rglob("*")):
        if path.is_file() and not path.name.startswith(".") and path.suffix not in {".br", ".gz"}:
            archive.write(path, "Rise/web/rise/" + path.relative_to(GAME).as_posix())


def add_launcher(archive):
    for name in ["play.py", "START-HERE.txt"]:
        archive.write(HERE / name, "Rise/" + name)
    mac = ZipInfo("Rise/Play Rise.command")
    mac.create_system = 3
    mac.external_attr = 0o100755 << 16
    archive.writestr(mac, '#!/bin/sh\ncd "$(dirname "$0")" || exit 1\nexec python3 play.py\n')
    archive.writestr(
        "Rise/Play Rise.cmd",
        '@echo off\r\ncd /d "%~dp0" || exit /b 1\r\npy -3 play.py\r\nif errorlevel 1 pause\r\n',
    )


def add_guide(archive):
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    start = readme.index("## Your first game")
    end = readme.index("## Run this version locally")
    archive.writestr(
        "Rise/README.md",
        "# Rise\n\n[Start here](START-HERE.txt) · [Player guide](docs/guide.md)\n\n"
        + readme[start:end].rstrip() + "\n",
    )
    archive.write(ROOT / "docs/guide.md", "Rise/docs/guide.md")
    for image in sorted((ROOT / "docs/screenshots").glob("*.webp")):
        archive.write(image, "Rise/docs/screenshots/" + image.name)


def main():
    with ZipFile(ARCHIVE, "w", compression=ZIP_DEFLATED) as archive:
        add_game(archive)
        add_launcher(archive)
        add_guide(archive)
    with ZipFile(ARCHIVE) as archive:
        damaged = archive.testzip()
        if damaged:
            raise ValueError(f"Could not verify {damaged}")
    print(ARCHIVE)


if __name__ == "__main__":
    main()
