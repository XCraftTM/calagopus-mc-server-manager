# Third-party notices

Minecraft is a trademark of Mojang Synergies AB. This project is not an official Minecraft product and is
not approved by or associated with Mojang or Microsoft.

The repository and the release files contain no game assets. Textures, models, fonts and language files
are downloaded from Mojang by the panel that runs the extension (the vanilla client jar) and stay in its
cache.

## Bundled in the helper plugin (`CalagopusMcManager.jar`)

| Library | License |
| --- | --- |
| [Gson](https://github.com/google/gson) | Apache License 2.0 |
| [Item-NBT-API](https://github.com/tr7zw/Item-NBT-API) | MIT License |
| [junixsocket](https://github.com/kohlschutter/junixsocket) | Apache License 2.0 |

## Bundled in helper mods for Java versions without unix sockets

| Library | License |
| --- | --- |
| [junixsocket](https://github.com/kohlschutter/junixsocket) | Apache License 2.0 |

## Data tables

- `src/assets/legacy-1.13.2.json.gz` maps the item and block ids of Minecraft 1.8–1.12 to their names since
  1.13. It is produced by running the game's own data fixers (`scripts/legacy-tables`).
- `src/assets/pump/*.txt` list block and biome names in the order of the game's data reports
  (`scripts/gen-pump-tables.py`).
- `src/assets/config-docs.json` describes settings of `server.properties` and of the Bukkit, Spigot, Paper,
  Purpur and Velocity configs.

## Services the extension talks to

[mcjars.app](https://mcjars.app), [Modrinth](https://modrinth.com), [Hangar](https://hangar.papermc.io),
[CurseForge](https://www.curseforge.com), [SpigotMC](https://www.spigotmc.org), the Mojang API and GitHub
(Pumpkin releases). Their content belongs to them and their terms apply.

The Rust and JavaScript dependencies are not part of this repository; the panel that builds the extension
brings them.
