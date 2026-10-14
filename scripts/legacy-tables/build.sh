#!/usr/bin/env bash
# Regenerates src/assets/legacy-1.13.2.json.gz from the game's own data fixers.
#   usage: scripts/legacy-tables/build.sh <unpacked server jar (26.1+)> <its libraries folder>
# Dump.java reads the 1.8–1.12 → 1.13 tables (blocks, items, potions, spawn eggs, enchantments,
# entities, statistics); Fix.java runs them through the data fixer up to 1.13.2 (data version 1631).
# Needs a JDK 25.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
jar=$1; libs=$2
cp="$jar:$(find "$libs" -name '*.jar' | tr '\n' ':')"
work="$(mktemp -d)"
cp "$here/Dump.java" "$here/Fix.java" "$work/"
cd "$work"
javac -cp "$cp" -d . Dump.java Fix.java
java -cp ".:$cp" Dump > legacy.json
java -cp ".:$cp" Fix 1631 > legacy-1631.json
python3 -c "import json,gzip,sys; d=json.load(open('legacy-1631.json')); open(sys.argv[1],'wb').write(gzip.compress(json.dumps(d,separators=(',',':')).encode(),9))" \
  "$here/../../src/assets/legacy-1.13.2.json.gz"
echo "wrote src/assets/legacy-1.13.2.json.gz"
