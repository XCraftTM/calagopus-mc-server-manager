#!/usr/bin/env python3
"""Regenerates classes-<mc>.json: Mojang class names → the MCP class names Forge 1.16.5 keeps
(its "official" mappings only rename methods and fields). Through the obfuscated names: Mojang's
mappings (Mojang → obf) and MCPConfig's joined.tsrg (obf → MCP), both in ForgeGradle's cache after
one build of that version.
    usage: classes.py <mc> <client_mappings.txt> <server_mappings.txt> <joined.tsrg>"""
import json, re, sys

mc, client, server, tsrg = sys.argv[1:5]
mojang = {}
for f in (client, server):
    for line in open(f):
        m = re.match(r'^(\S+) -> (\S+):$', line)
        if m:
            mojang.setdefault(m.group(1), m.group(2))
mcp = {}
for line in open(tsrg):
    if line[:1] in ('\t', ' '):
        continue
    parts = line.split()
    if len(parts) == 2 and '(' not in parts[1]:
        mcp[parts[0]] = parts[1].replace('/', '.')
table = {}
for name, obf in mojang.items():
    to = mcp.get(obf)
    if to and to != name and name.startswith('net.minecraft.'):
        table[name.replace('$', '.')] = to.replace('$', '.')
json.dump(table, open(f'classes-{mc}.json', 'w'), indent=0, sort_keys=True)
print(f'{len(table)} classes')
