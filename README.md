# Minecraft Server Manager for Calagopus

A [Calagopus Panel](https://github.com/calagopus/panel) extension that adds a **Minecraft** section to every
Minecraft: Java Edition server: a full **player manager**, a **world map**, a **world manager** with every game
rule, **content** (plugins, mods, datapacks) and quick settings. It works with the saved
data on any server (Vanilla, Paper, Spigot, Fabric, Forge, …) and gets live data and in-game editing from an
optional helper plugin for Spigot, Paper (and forks, including Folia), Velocity, BungeeCord and Waterfall, or the
helper mod for Fabric, Quilt, Forge and NeoForge.

![Player overview](docs/images/player-overview.png)

## Features

**Overview**
- Identifies the server software, version and build by the SHA-256 of the server jar on
  [mcjars.app](https://mcjars.app), and tells you when a newer build exists
- Helper plugin status with one-click install and update
- Live TPS, MSPT, memory, uptime; world folder layout; the important `server.properties` values

**Players**
- Everyone who ever joined (player files, user cache, ops, whitelist, bans), with online state, game mode,
  health, hunger, ping, dimension and LuckPerms rank; filters, search and sorting
- On wide screens the list and the chat stay docked on the left while you work on a player; right-click a player
  for quick actions
- **Player page** with tabs:
  - **Overview**: a 3D skin you can rotate, the game's HUD bars (hearts, hunger, armor, XP) that you can drag to
    change, precise inputs, game mode switcher, flight/invulnerability/speeds, effects, attributes
  - **Inventory**: inventory, armor, off hand and ender chest laid out like the game; shulker boxes and bundles open
    in their own closeable tabs; drag & drop between all of them; right-click to edit, duplicate, remove, copy and
    paste (as SNBT); six personal template slots to keep items and copy them into any inventory; **snapshots**
    from before every change (edits, kills, restores) to look at and restore with one click
  - **Item builder**: item picker with every item as an icon (and the game's tooltip), count, styled name and lore, enchantments, durability, unbreakable,
    glint, dye, potions and custom effects, armor trims, raw data components and full SNBT, with a live preview
  - Items, tooltips and text are drawn **with the game's own assets and font**, including enchantment glint, dye and
    potion tints, trims, block models, shulker boxes, chests and heads. The server's resource pack (from
    `server.properties`) is layered on top, like the game does; models are picked like the game picks them
    (custom model data, damage, components, older `overrides`), so custom items of plugin packs show their own models;
    compasses and clocks in a player's inventory point and tick like for that player; pack overlays per version apply
  - **Statistics**: highlights plus every category (mined, crafted, used, broken, picked up, dropped, killed, killed by)
  - **Advancements**: all advancements with the game's frames, icons and titles, done/missing
  - **Location**: map with the player, respawn point and last death; teleport anywhere, also offline players
  - **History**: joins, leaves (with session length), deaths, kills, advancements, game mode and dimension changes,
    and a 30-day activity chart
  - **Notes**: staff notes per player
- **Actions**: message, title, action bar, heal, feed, clear effects, teleport to player or spawn, lightning, kill,
  kick, (temporary) ban, IP ban, unban, op/deop, whitelist, freeze, mute; send to server on Velocity
  (heal, feed and clear effects also on offline players, in their saved data)
- **Bulk actions**: select players (online, all listed, or one by one) and message, title, kick, heal, whitelist, op,
  ban, freeze or mute them at once; **broadcast** a message, title or action bar to everyone online; whitelist
  several names at once

**World map**
- Top-down map rendered from the region files with colors taken from the game's textures and biome tints, with
  water depth and height shading; nether view below the roof
- All online players as heads (with facing), optionally the last known position of offline players

**Content**
- Plugins, mods and datapacks from Modrinth, Hangar, CurseForge (with an API key) and SpigotMC: search every store
  at once or one store with all its filters, installed projects marked in the results
- **Modpacks** from Modrinth (`.mrpack`) and CurseForge (the author's server pack when there is one): the server
  files, checked against the pack's hashes, client-only mods left out, configs merged in; update and remove later
- **Project pages** in the panel: the store's description (Markdown or HTML, with images and videos), the gallery,
  and quick links to the website, source, issues, wiki, Discord and donations
- **Changelogs** of everything between the installed and the new version before you update
- Installs the right file for the server (Paper before Spigot, Folia-only on Folia, the server's Minecraft version)
  with required dependencies
- Installed list with source, version and updates that keep the same variant (a Paper build stays a Paper build),
  enable/disable, remove, update all
- Override the detected software and Minecraft version when detection is wrong

**Worlds**
- Every world, grouped like the game keeps them (main world, nether, end; extra Bukkit worlds), for both world
  layouts
- Every game rule with its description, categorized and searchable, per world (Bukkit keeps them per world), with
  a sync mode that changes all worlds of a group at once; applied live or written to the right file for the version
- Time, weather, world spawn and world border of the main world, and its datapacks
- Create, delete and recreate worlds (default, superflat with the singleplayer presets such as The Void or
  Redstone Ready, large biomes, amplified), see and set seeds; players are kicked from a world before it goes
- Size and last played of every world; **download** a world as a zip (saved first) and **import** one from an
  archive (singleplayer saves, server folders, map downloads): as a new world while Spigot/Paper runs, or in place of
  the main world (with a backup that comes back if anything fails); worlds from newer versions are refused
- Datapacks of other worlds, which Spigot/Paper don't load, can be moved to the main world

**Configs**
- `server.properties`, `bukkit.yml`, `spigot.yml`, the Paper and Purpur configs and `velocity.toml` as settings with
  descriptions, choices and limits; edits keep the file's comments and layout
- The defaults of your exact server build from [mcjars.app](https://mcjars.app): which settings you changed, reset
  to default, and a side-by-side diff
- Plugin and mod configs (YAML, TOML, JSON) as settings too: nested sections as a tree to fold, lists edited item by
  item (add, remove, reorder)
- The player lists as tables: operators (level, joins when full), whitelist, banned players and IPs (reason,
  duration), the user cache; add by name (the uuid follows the server's online mode). A running server takes
  additions and removals at once through the game, a stopped one gets the file. `eula.txt` as a switch
- Every config as text with syntax checks before saving, and NBT files (`level.dat`, player data, saved data) as a
  typed tree

**Admin settings**
- Switch single modules off for the whole panel (players, inventories, moderation, notes, bulk actions, chat, map,
  worlds, content, quick settings, server versions, configs); the panel then refuses their requests too
- Choose the servers that get the Minecraft section: detected by egg, only listed eggs, or detected except listed eggs

**Chat and Quick Settings**
- The players' chat (nothing else from the console), a box to talk as yourself, and private conversations with
  single players (they answer with `/panelreply`)
- Quick Settings: the server icon and MOTD, shown like the game's server list (icon, name, player count, two MOTD
  lines at the game's width; with a resource pack, also in the vanilla font), difficulty, default game mode,
  whitelist, view distance, … each with a description; settings that only apply after a restart are marked (the
  helper applies most of them live, without it difficulty, game mode and whitelist go through console commands)
- Quick Settings has tabs: **Settings**, **Resource pack**, **Server information**
- **Server Version** (its own page): every server software [mcjars.app](https://mcjars.app) knows (Paper, Purpur, Fabric, Forge,
  NeoForge, Velocity, …) by category with what they run (plugins, mods, proxy), what they are a fork of and what they
  are known for, and when they were last updated; their versions (snapshots can be hidden) with release date, Java
  version and newest build, and builds with change notes; the running build is marked (a click opens its software)
  and newer builds offered. Installing stops the server, runs the build's install steps, follows the build's Java
  version with the Docker image, optionally accepts the EULA or starts clean, and starts the server again. Admins can
  hide software and move servers to another egg per software (e.g. a proxy egg for Velocity)
- **Resource pack** (in Quick Settings): what players get (icon, description, format, size, SHA-1 check), its
  `server.properties` settings, and hosting a pack from the server's files in the panel's own assets (one per server)

**Texture packs**
- Every user can upload their own resource packs (Faithful 32x/64x, …) in their **account settings**;
  only they see them, on every server. Item icons, 3D models, armor, text and the advancement screen use them
- Admins can set panel-wide default packs; each user can switch them off for themselves
- Order like in the game: server resource pack, the user's packs, the panel defaults, vanilla. The world map keeps the
  shared textures

| | |
| --- | --- |
| ![Inventory](docs/images/inventory.png) | ![Shulker box](docs/images/shulker.png) |
| ![Item builder](docs/images/item-builder.png) | ![Statistics](docs/images/statistics.png) |
| ![Advancements](docs/images/advancements.png) | ![Location](docs/images/location.png) |
| ![Overview](docs/images/overview.png) | ![World map](docs/images/map.png) |
| ![Players](docs/images/players.png) | ![History](docs/images/history.png) |

## Requirements

- Calagopus Panel **1.2.6** or newer, on the `:heavy` image (or any setup that can build extensions)
- Wings on Linux (the helper plugin is reached through a Wings socket tunnel)
- Minecraft: Java Edition **1.8 – 26.x** for saved data. Both world layouts are supported and detected
  automatically: up to **1.21.11** (`world/playerdata`, `world_nether/DIM-1`, …) and **26.1+**
  (`world/players/data`, `world/dimensions/minecraft/…`). Data of 1.8–1.12 (before "the flattening") is shown as
  the items and blocks it became in 1.13, and written back in the old format.
- [Pumpkin](https://pumpkinmc.org) (the server written in Rust, 26.3 and 26.4): its settings (`pumpkin.toml`), the
  player lists in `data/`, worlds and the map of its own chunk format (`.pump`), player files, console commands and
  installing its releases. There is no helper for Pumpkin, so it works like a vanilla server without one: saved
  data and what console commands can do.
- Helper plugin: Spigot, Paper and forks (Purpur, Folia, …) **1.8.8 – 26.x** on Java 8 or newer, Velocity
  **3.3+**, BungeeCord and Waterfall
- Helper mod (server-side only, players don't need it):

  | Loader | Minecraft |
  | --- | --- |
  | Fabric, Quilt | every version from 1.20 to 26.4.1; 1.16.2–1.16.5, 1.17–1.17.1, 1.18.2, 1.19.1–1.19.2, 1.19.4 |
  | Forge | every version from 1.20.1 to 26.4.1; 1.16.5, 1.18.2, 1.19.2 |
  | NeoForge | every version from 1.20.1 to 26.4.1 |

Tested on real servers: the plugin on Paper 1.8.8 (Java 8), 1.12.2, 1.16.5 (Java 11), 1.20.1 (Java 17), 26.1.2,
26.4.1, Velocity and BungeeCord; the mod on Fabric 1.16.5, 1.20.1, 1.21.11, 26.1.2 and 26.4.1, Forge 1.16.5, 1.18.2,
1.19.2, 1.20.1, 1.20.6, 1.21.6, 26.1.2 and 26.4.1, NeoForge 1.20.1, 1.20.2, 1.20.4, 1.21.1, 26.1.2 and 26.4.1.

## Installation

1. Download `dev_xcrafttm_mcmanager.c7s.zip` from the [releases](../../releases).
2. In the panel go to **Admin → Extensions**, upload the file and let the panel rebuild.
3. Optional: review the settings under **Admin → Extensions → Minecraft Server Manager**.
4. Grant the **Minecraft server manager** permissions to subusers/roles that should see it (server owners and admins
   have them already).

The **Minecraft** section appears in the sidebar of servers whose egg looks like Minecraft (by its features, name or
a Java `-jar` startup command). It can be collapsed with its header.

### The helper plugin (optional, recommended)

Open **Minecraft → Overview** and click **Install helper plugin**, then restart the server. The panel writes
`plugins/CalagopusMcManager.jar` itself; no configuration is needed. The same jar runs on Spigot, Paper, Folia,
Velocity, BungeeCord and Waterfall, from 1.8.8 to 26.x. It is also attached to every release if you prefer to install
it by hand. With the plugin, the panel changes things through the server's Java API (no console commands).

| Without the plugin | With the plugin |
| --- | --- |
| Data from the saved files (players save every few minutes and on quit) | Live data, refreshed every few seconds |
| Edits to offline players go into their player file | Edits apply instantly in game, online or offline |
| Online players: game mode, XP, teleport, effects and items through console commands | Everything, including health, hunger, flight, speed, moving items |
| — | Join/death/kill/advancement history, freeze, mute, TPS and memory |

### The helper mod (Fabric, Quilt, Forge, NeoForge)

Modded servers get **Install helper mod** in the same place. The panel picks the jar for the server's loader and
Minecraft version and writes `mods/CalagopusMcManager-<loader>-<version>.jar`; restart the server to load it. It is
server-side only (clients without it can join) and needs no other mods, not even Fabric API.

The mod brings live player data, editing of online players (health, hunger, game mode, live in-memory inventory edits), instant chat in both directions, titles with timing and the server's
enchantment registry (modded enchantments in the item builder), bans, ops and the whitelist, server settings, time,
weather, spawn, world border, game rules and datapacks. Join history, freeze, mute and TPS stay plugin-only for now.

Mods are compiled against one Minecraft version, so the extension bundles a jar per loader and version range (56 in
all) and picks the right one. They come from one source with version conditions (`mod/preprocess.gradle`); see
`scripts/build-mods.sh` for the list. Versions without a jar work with saved data and console commands.

## Permissions

| Permission | Allows |
| --- | --- |
| `mc-manager.players-read` | Viewing players, inventories, statistics, advancements, history |
| `mc-manager.players-edit` | Changing game mode, health, hunger, XP, effects, position; messages, heal, … |
| `mc-manager.players-inventory` | Adding, moving, editing and removing items |
| `mc-manager.players-moderate` | Kick, ban, mute, freeze, op, whitelist, and seeing IP addresses |
| `mc-manager.players-notes` | Reading and writing staff notes |
| `mc-manager.map` | The world map |
| `mc-manager.plugin` | Installing the helper plugin |
| `mc-manager.chat` | Reading the chat and sending messages under one's own panel name |
| `mc-manager.settings` | Changing common `server.properties` keys, game rules, time, weather, spawn, border, the icon, pre-generation and the resource pack (hosting a pack from server files also needs `files.read-content`) |
| `mc-manager.worlds` | Viewing, creating, importing, downloading, deleting and recreating worlds (deleting, recreating, replacing the main world and removing datapacks also need `files.delete`; downloading needs `files.read-content`; importing needs `files.create`) |
| `mc-manager.versions` | Browsing and installing server software versions (also needs `files.update`, starting clean `files.delete`; changing Docker image or startup command needs `startup.docker-image` / `startup.command`) |
| `mc-manager.content` | Browsing, installing, updating, disabling and removing plugins, mods, datapacks and modpacks; content settings |
| `mc-manager.configs` | The config editor (reading also needs the panel's `files.read-content`, saving `files.update`) |

Downloading a world needs the panel's `files.read-content`, importing one `files.create`.

Texture packs are managed by everyone who can open the Minecraft section; the user permission
`mc-manager.texture-packs` exists so API keys can be scoped. Admins choose the limits (on/off, packs per user, size).

Every change is written to the server's activity log (`server:mcmanager.*`).

## FAQ

**Does it send data anywhere?** Only these lookups, each of which can be switched off in the settings: the jar's
SHA-256 to mcjars.app, player UUIDs/names to the Mojang API for skins, and downloads of the vanilla client jar
(Mojang) and the server's resource pack. The Server Version page also loads the list of Pumpkin releases from
GitHub (not when an administrator hid that software). Everything is cached (default: the system temp directory).

**Is the plugin reachable from the internet?** No. It listens on a unix socket file (`.mcmanager.sock`) in the server
folder, which only processes in the container and Wings can reach. No ports, no tokens.

**Can I edit a player while they are online without the plugin?** Partly: game mode, XP, effects, teleports and
single item slots go through console commands. Health, hunger and flight need the plugin or the player to be offline.

**Where are uploaded texture packs stored?** In the panel database (in chunks, deduplicated by hash), so they survive
a lost cache directory and are part of database backups. A copy is unpacked into the cache directory for reading.
Uploads go in chunks of up to 4 MiB, smaller if a proxy rejects that.

**What happens if I edit an offline player?** Their `.dat` file is rewritten (the previous one is kept as
`<uuid>.dat_old`, like the game does) and the changes apply when they join.

---

## How it works

```text
Browser ──HTTP──▶ Panel + extension ──Wings API──▶ server files (NBT, JSON, region files)
                          │
                          └──Wings socket tunnel──▶ .mcmanager.sock ──▶ helper plugin (live data)
```

- **Backend** (`src/`, Rust): reads files through the Wings file API, parses NBT (binary and SNBT, gzip/zlib,
  modified UTF-8) and region files itself, and talks to the plugin over newline-delimited JSON on the socket tunnel.
  - `mc/world.rs` detects the world layout from what is on disk (legacy, 26.1+, Bukkit extra worlds, datapack
    dimensions)
  - `mc/item.rs` converts item stacks for every storage format since 1.13 (legacy `tag`, 1.20.5–1.21.4 data
    components with JSON text, 1.21.5+ components with NBT text) into one view model and back, keeping unknown
    components untouched
  - `mc/player.rs` reads and patches player data, including the 1.21.5 move of armor/off hand into `equipment`
  - `players.rs` decides per change whether it goes to the plugin, the player file or the console
  - `mc/assets.rs`, `mc/models.rs`, `mc/colors.rs`, `mc/region.rs`: the vanilla client jar plus resource pack as an
    asset stack, item model resolution (`items/*.json` select/condition/special and legacy `models/item`), block
    colors averaged from textures, and map rendering for chunk formats 1.13–26.x
  - `detect.rs` hashes the jar (Wings fingerprints) and asks mcjars.app; `level.dat` and the plugin fill the gaps
  - `pumpkin.rs` shows Pumpkin's `pumpkin.toml` under the `server.properties` names the rest works with and offers
    its GitHub releases as builds; `mc/pump.rs` reads its region format (the id tables for chunks written with
    numeric ids are made by `scripts/gen-pump-tables.py`)
- **Frontend** (`frontend/src/`, React): the pages, plus a small canvas renderer that draws block models
  isometrically (and the 3D skin with the same code), the bitmap font renderer, and the map viewer.
- **Plugin** (`plugin/`, Java 8/17): unix domain socket server, request handlers per platform, history
  log in `plugins/CalagopusMcManager/history/<uuid>.jsonl`, freeze/mute state. Items travel as full NBT on Paper
  (`serializeAsBytes`) or via Item-NBT-API on Spigot/older servers, so nothing is lost.
- **Mod** (`mod/`, Java 25): the plugin's socket server plus one shared handler (`mod/common`) on the game's own
  classes, and a thin entry point per loader (`mod/fabric` with mixins, `mod/forge`, `mod/neoforge` with events).

## Building

```bash
# helper plugin → src/assets/CalagopusMcManager.jar (embedded into the extension)
cd plugin && ./gradlew bundle && cd ..
# helper mods for every loader and Minecraft line → src/assets/mods/ (needs a Java 25 JDK)
scripts/build-mods.sh
# extension archive → dist/dev_xcrafttm_mcmanager.c7s.zip
python3 scripts/package.py
# only when Mojang's data fixers change: the 1.8–1.12 tables (src/assets/legacy-1.13.2.json.gz)
scripts/legacy-tables/build.sh <unpacked 26.x server jar> <its libraries folder>
```

Setting descriptions for the config editor live in `src/assets/config-docs.json` (by file and dotted key; a value
is a description or `{ "desc", "choices", "min", "max" }`).

Development inside a panel checkout (release-1.2.6 or newer):

```bash
scripts/dev-link.sh /path/to/panel        # copies the extension in; run again after changes
cd /path/to/panel/frontend && pnpm typecheck && pnpm biome:validate
cd .. && SQLX_OFFLINE=true cargo clippy -p dev_xcrafttm_mcmanager -- -D warnings
SQLX_OFFLINE=true cargo test -p dev_xcrafttm_mcmanager
```

See [docs/ROADMAP.md](docs/ROADMAP.md) for what comes next.

## Help and feedback

- Bugs and ideas: [issues](../../issues) (see [CONTRIBUTING.md](CONTRIBUTING.md) for what a report needs)
- Security problems: privately, see [SECURITY.md](SECURITY.md)
- What changed in each version: [CHANGELOG.md](CHANGELOG.md)

## License

Licensed under the [GNU General Public License v3.0](LICENSE) (`GPL-3.0-only`). Bundled libraries and data are listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Minecraft is a trademark of Mojang Synergies AB. This project is not an official Minecraft product and is not
approved by or associated with Mojang or Microsoft.
