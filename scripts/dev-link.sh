#!/usr/bin/env bash
# Copies this repository into a Calagopus panel checkout for development, like
# `panel-rs extensions add` would: backend-extensions/<id>, the frontend compat link, the
# node_modules link, the generated tsconfig and the generated internal extension list.
# Run it again after every change (it syncs).
#
#   scripts/dev-link.sh /path/to/panel
set -euo pipefail

PANEL=$(realpath "${1:?usage: dev-link.sh <panel checkout>}")
REPO=$(realpath "$(dirname "$0")/..")
PKG=$(python3 -c "import tomllib; print(tomllib.load(open('$REPO/Metadata.toml','rb'))['package_name'])")
ID=${PKG//./_}
DEST="$PANEL/backend-extensions/$ID"

# copy, don't symlink: vite and tsc resolve modules from the real path, which must be inside the panel
[ -L "$DEST" ] && rm "$DEST"
mkdir -p "$DEST"
rsync -a --delete \
  --exclude .git --exclude target --exclude node_modules --exclude dist \
  --exclude 'plugin/build' --exclude 'plugin/.gradle' --exclude 'frontend/tsconfig.json' \
  "$REPO/" "$DEST/"
ln -sfn "../../backend-extensions/$ID/frontend" "$PANEL/frontend/extensions/$ID"
ln -sfn ../frontend/node_modules "$PANEL/backend-extensions/node_modules"
if [ -d "$REPO/migrations" ]; then
  mkdir -p "$PANEL/database/extension-migrations"
  ln -sfn "../../backend-extensions/$ID/migrations" "$PANEL/database/extension-migrations/$ID"
fi

# the same tsconfig `panel-rs extensions add` generates
cat > "$DEST/frontend/tsconfig.json" <<'JSON'
{
  "compilerOptions": {
    "jsx": "react-jsx",
    "moduleResolution": "bundler",
    "module": "esnext",
    "target": "esnext",
    "allowImportingTsExtensions": true,
    "noEmit": true,
    "paths": {
      "@/*": ["../../../frontend/src/*"]
    },
    "types": ["../../../frontend/src/vite-env.d.ts"]
  },
  "include": ["src"]
}
JSON

# regenerate backend-extensions/internal-list (same output as `panel-rs extensions resync`)
python3 - "$PANEL" <<'PY'
import sys, tomllib, pathlib, json
panel = pathlib.Path(sys.argv[1])
ext_root = panel / "backend-extensions"
pkgs = []
for d in sorted(ext_root.iterdir()):
    if not d.is_dir() or d.name in ("internal-list", "node_modules"):
        continue
    try:
        meta = tomllib.loads((d / "Metadata.toml").read_text())
        cargo = tomllib.loads((d / "Cargo.toml").read_text())["package"]
    except FileNotFoundError:
        continue
    pkgs.append((d.name, meta, cargo))
il = ext_root / "internal-list"
(il / "src").mkdir(parents=True, exist_ok=True)
deps = "".join(f'{m["package_name"].replace(".", "_")} = {{ path = "../{name}" }}\n' for name, m, _ in pkgs)
(il / "Cargo.toml").write_text((il / "Cargo.template.toml").read_text() + deps)
q = json.dumps
exts = ""
for _, m, c in pkgs:
    exts += f"""
        ConstructedExtension {{
            metadata_toml: MetadataToml {{
                package_name: {q(m["package_name"])}.to_string(),
                name: {q(m["name"])}.to_string(),
                panel_version: semver::VersionReq::parse({q(m["panel_version"])}).unwrap(),
                license_text: None,
            }},
            package_name: {q(m["package_name"])},
            description: {q(c.get("description", ""))},
            authors: &[{", ".join(q(a) for a in c.get("authors", []))}],
            version: semver::Version::parse({q(c["version"])}).unwrap(),
            extension: Arc::new({m["package_name"].replace(".", "_")}::ExtensionStruct::default()),
        }},"""
body = f"vec![{exts}\n    ]" if exts else "vec![]"
(il / "src/lib.rs").write_text(f"""#![allow(clippy::default_constructed_unit_structs)]
#![allow(unused_imports)]

use shared::extensions::{{ConstructedExtension, distr::MetadataToml}};
use std::sync::Arc;

pub fn list() -> Vec<ConstructedExtension> {{
    {body}
}}
""")
print("internal-list:", [p[1]["package_name"] for p in pkgs])
PY
echo "synced $PKG into $PANEL"
