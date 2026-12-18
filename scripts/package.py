#!/usr/bin/env python3
"""Builds dist/<identifier>.c7s.zip in the layout `panel-rs extensions export` produces.

The archive needs explicit directory entries (backend/, backend/src/, frontend/, frontend/src/),
otherwise the panel rejects it.
"""
import re
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SKIP = {"node_modules", "target", ".git", "dist", "__pycache__"}
SKIP_FILES = {"tsconfig.json"}


def referenced_mod_jars(mods_dir: Path) -> set[str]:
    mods_rs = mods_dir / "mods.rs"
    if not mods_rs.is_file():
        raise SystemExit("src/assets/mods/mods.rs is missing; run scripts/build-mods.sh first")
    found = set(re.findall(r'/src/assets/mods/([^"\\]+\.jar)"', mods_rs.read_text()))
    if not found:
        raise SystemExit("src/assets/mods/mods.rs references no jars; run scripts/build-mods.sh first")
    missing = sorted(j for j in found if not (mods_dir / j).is_file())
    if missing:
        raise SystemExit(f"missing helper mod jars referenced by mods.rs: {', '.join(missing)}")
    return found


def entries_under(base: Path, allowed_mods: set[str] | None = None):
    mods_dir = ROOT / "src" / "assets" / "mods"
    for path in sorted(base.rglob("*")):
        rel = path.relative_to(ROOT)
        if SKIP.intersection(rel.parts) or path.name in SKIP_FILES:
            continue
        if allowed_mods is not None and path.parent == mods_dir and path.suffix == ".jar" and path.name not in allowed_mods:
            continue
        yield path


def add(zf: zipfile.ZipFile, path: Path, name: str):
    if path.is_dir():
        zf.writestr(zipfile.ZipInfo(name.rstrip("/") + "/"), b"")
    else:
        zf.write(path, name)


def add_tree(zf: zipfile.ZipFile, src: Path, dest: str, allowed_mods: set[str] | None = None):
    add(zf, src, f"{dest}/")
    for p in entries_under(src, allowed_mods=allowed_mods):
        add(zf, p, f"{dest}/{p.relative_to(src).as_posix()}")


def main():
    meta = tomllib.loads((ROOT / "Metadata.toml").read_text())
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text())
    identifier = meta["package_name"].replace(".", "_")
    if cargo["package"]["name"] != identifier:
        raise SystemExit(f"Cargo.toml package name {cargo['package']['name']!r} != {identifier!r}")
    jar = ROOT / "src" / "assets" / "CalagopusMcManager.jar"
    if not jar.is_file() or jar.stat().st_size < 1024:
        raise SystemExit("src/assets/CalagopusMcManager.jar is a placeholder; run `./gradlew bundle` in plugin/ first")
    allowed_mods = referenced_mod_jars(ROOT / "src" / "assets" / "mods")

    out = ROOT / "dist" / f"{identifier}.c7s.zip"
    out.parent.mkdir(exist_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        add(zf, ROOT / "Metadata.toml", "Metadata.toml")
        add(zf, ROOT, "backend/")
        add(zf, ROOT / "Cargo.toml", "backend/Cargo.toml")
        add_tree(zf, ROOT / "src", "backend/src", allowed_mods=allowed_mods)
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
