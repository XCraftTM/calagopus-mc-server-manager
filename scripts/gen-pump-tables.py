#!/usr/bin/env python3
"""Writes the id tables for Pumpkin's older chunk payloads (PCHK 1-3, numeric ids) to src/assets/pump.

usage: gen-pump-tables.py <data version> <generated dir> [<data version> <generated dir> ...]

<generated dir> is the output of the game's data generator for that version:
  java -DbundlerMainClass=net.minecraft.data.Main -jar server.jar --reports --server --output <dir>
Block state ids are the game's own (reports/blocks.json); Pumpkin numbers biomes in alphabetical order.
"""
import json, os, sys

out_dir = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "assets", "pump")
os.makedirs(out_dir, exist_ok=True)
args = sys.argv[1:]
for dv, gen in zip(args[::2], args[1::2]):
    blocks = json.load(open(os.path.join(gen, "reports", "blocks.json")))
    rows, next_id = [], 0
    for name, block in sorted(blocks.items(), key=lambda kv: min(s["id"] for s in kv[1]["states"])):
        ids = sorted(s["id"] for s in block["states"])
        assert ids == list(range(next_id, next_id + len(ids))), name
        next_id += len(ids)
        rows.append(f"{name.removeprefix('minecraft:')} {len(ids)}")
    biomes = sorted(f[:-5] for f in os.listdir(os.path.join(gen, "data", "minecraft", "worldgen", "biome")) if f.endswith(".json"))
    assert len(biomes) <= 256
    with open(os.path.join(out_dir, f"{dv}.txt"), "w") as f:
        f.write("\n".join(rows) + "\n\n" + "\n".join(biomes) + "\n")
    print(dv, len(rows), "blocks,", next_id, "states,", len(biomes), "biomes")
