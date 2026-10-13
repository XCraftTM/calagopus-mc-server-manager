#!/usr/bin/env python3
"""Builds dist/<identifier>.c7s.zip in the layout `panel-rs extensions export` produces.

The archive needs explicit directory entries (backend/, backend/src/, frontend/, frontend/src/),
otherwise the panel rejects it.
"""
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SKIP = {"node_modules", "target", ".git", "dist", "__pycache__"}
SKIP_FILES = {"tsconfig.json"}


def entries_under(base: Path):
    for path in sorted(base.rglob("*")):
        rel = path.relative_to(ROOT)
        if SKIP.intersection(rel.parts) or path.name in SKIP_FILES:
            continue
        yield path


def add(zf: zipfile.ZipFile, path: Path, name: str):
    if path.is_dir():
        zf.writestr(zipfile.ZipInfo(name.rstrip("/") + "/"), b"")
    else:
        zf.write(path, name)


def add_tree(zf: zipfile.ZipFile, src: Path, dest: str):
    add(zf, src, f"{dest}/")
    for p in entries_under(src):
        add(zf, p, f"{dest}/{p.relative_to(src).as_posix()}")


def main():
    meta = tomllib.loads((ROOT / "Metadata.toml").read_text())
    identifier = meta["package_name"].replace(".", "_")
    jar = ROOT / "src" / "assets" / "CalagopusMcManager.jar"
    if jar.stat().st_size < 1024:
        raise SystemExit("src/assets/CalagopusMcManager.jar is a placeholder; run `./gradlew bundle` in plugin/ first")
    mods = ROOT / "src" / "assets" / "mods"
    if not list(mods.glob("*.jar")) or not (mods / "mods.rs").is_file():
        raise SystemExit("src/assets/mods has no helper mod jars; run scripts/build-mods.sh first")

    out = ROOT / "dist" / f"{identifier}.c7s.zip"
    out.parent.mkdir(exist_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        add(zf, ROOT / "Metadata.toml", "Metadata.toml")
        add(zf, ROOT, "backend/")
        add(zf, ROOT / "Cargo.toml", "backend/Cargo.toml")
        add_tree(zf, ROOT / "src", "backend/src")
        fe = ROOT / "frontend"
        add(zf, fe, "frontend/")
        add(zf, fe / "package.json", "frontend/package.json")
        for sub in ("src", "public"):
            if (fe / sub).is_dir():
                add_tree(zf, fe / sub, f"frontend/{sub}")
        if (ROOT / "migrations").is_dir():
            add_tree(zf, ROOT / "migrations", "migrations")
    print(f"wrote {out.relative_to(ROOT)} ({out.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
