# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [1.0.1] - 2026-12-19

### Fixed

- Server Version: added the missing `versions.steps.downloading` translation key that crashed the page into the error
  boundary immediately after starting any version installation (including Velocity).
- Guarded `useExtTranslations()` and `getExtTranslations()` against throwing on missing keys so an unknown backend
  step, external API category or partial locale falls back cleanly instead of crashing a page.
- Hardened rendering against edge-case inputs across pages: `installed.build`/`latest` nullability, `per_page === 0`
  and missing Java versions on Server Version, UTC date parsing and `Intl` formatting in snapshots/notes/content,
  hex validation before `BigInt` in default skin hashing, numeric type checks on Quick Settings and Location, and
  parsed storage validation in Worlds and Chat.

## [1.0.0] - 2026-12-18

### Added

- Minecraft 26.4 and 26.4.1: helper mods for Fabric, Quilt, Forge and NeoForge, and the helper plugin on Paper 26.4.1.
  The map reads chunks of 26.4 (their status moved to a lower-case key), and the World Manager finds the world
  folder on Paper 26.4, where the main world reports its overworld dimension folder.
- Pumpkin (the Minecraft server written in Rust) is recognised and managed like a vanilla server without a helper:
  - Quick Settings, the resource pack and creating or regenerating the world read and write `pumpkin.toml` (in place,
    under the same names as `server.properties`); game rules as on 26.x.
  - Players, operators, whitelist and bans use the lists in `data/`, with Pumpkin's own date format for bans; the
    Config editor opens them as tables and `pumpkin.toml` as a known config.
  - The map renders Pumpkin's region format (`.pump`), both the chunks that name their blocks and the older ones
    with numeric ids (26.3 and 26.4).
  - Server Version lists Pumpkin with its GitHub releases (and the nightly builds) and installs one: the binary for
    the node's processor, made executable, with a first `pumpkin.toml` on the server's port that takes over the
    common settings of a `server.properties` before it. The server's egg has to start Pumpkin, or an administrator
    assigns the Pumpkin egg to the software in the extension's settings.
- A world nobody has joined yet (no `players/` folder) is recognised as a 26.1+ world by its dimension folders.

- Server Version: bigger cards with what each software runs (plugins, mods, proxy), what it is a fork of and what it
  is known for, and when it was last updated; versions with their release date, Java version, newest build and chips
  (latest, snapshot, experimental build, unsupported). Snapshots can be hidden (remembered per browser). The card of
  the running software opens its versions.
- Config editor: plugin and mod configs with nested sections show them as a tree to fold, and lists of values are
  edited item by item (add, remove, move) in YAML, TOML and JSON, keeping the file's comments.
- Quick Settings: the server icon moved into General, and the MOTD preview looks like the game's server list (icon,
  name, player count, two lines at the game's width), with a switch to the vanilla font when a resource or texture
  pack changes it. Settings that only apply after a restart are marked, by what the server can apply live (the
  helper plugin or mod applies most settings at once).
- Config editor: `ops.json`, `whitelist.json`, `banned-players.json`, `banned-ips.json` and `usercache.json` open as
  tables (add by name, levels, reasons, durations, remove); while the server runs, additions and removals go through
  the game like on the Players page. `eula.txt` opens as a switch.
- Content: project pages show the store's description (Markdown or HTML, sanitized; images and videos), the gallery,
  and links to the website, source, issues, wiki, Discord and donations.

- Item icons pick their model like the game: custom model data (floats, flags, strings and colours since 1.21.4,
  the number before), damage, count, block state and component values in item definitions (`select`,
  `condition`, `range_dispatch`), and the `overrides` of older models (custom model data, damage, trims). Custom
  items of plugin resource packs (ItemsAdder, Oraxen, Nexo, …) show their own models; flat parts of composite
  models stack.
- Items in a player's inventory know their holder: compasses point to spawn, their lodestone or the last death
  from the player's position and facing, clocks show the world's time, models can depend on the dimension or the
  selected hotbar slot; loaded crossbows show their arrow or rocket, `local_time` uses the real time.
- Resource pack overlays (folders per game version in `pack.mcmeta`) apply for the server's version, in packs,
  texture packs and mods.

- Held items on the player model are placed like the game does it: the arm's pivot, the game's hand offset and
  each model's own third-person transform (also for custom and modded items), the arm raised like the game's
  item pose, the model the game shows in a hand (the 3D trident, the spyglass), shields and tridents in their own
  entity frame.

- Live stream: the player list, open players and the main world's time and weather arrive over one Server-Sent
  Events stream (players, map, worlds and Quick Settings pages) instead of the browser asking every 1–10 seconds;
  one poller per server feeds every viewer and sends only changes (the server's uptime, tick time and memory at
  most every 10 seconds). Polling takes over while the stream is down.
- The map and the player's Location tab show positions 4 times a second (was every 1–2 seconds) over the stream,
  heads glide between updates and turn with the player; the Location tab's map glides along with the player;
  teleports jump.
- Players: the page of an offline player shows what the helper reported when they were last online (ping, client,
  language, IP, backend server), marked "Last online …" with the time. The panel keeps it per server in its
  database, written at most every 30 seconds while someone watches the player list or the player.
- Players: frozen and muted show (and toggle correctly) for offline players too, from the helper's `state.json`.
- Disabled player actions say why on hover (only while the player is online, needs the helper).
- Inventory snapshots: before every change from the panel (items edited, moved or cleared, the player killed, a
  snapshot restored) the player's inventory, armor, off hand and ender chest are kept in the panel's database, per
  server and player (the newest 50; edits by the same user within two minutes share one snapshot). **Snapshots** in
  the inventory tab lists them with time, user and reason, shows each one laid out like the inventory (items can be
  copied out with a right-click) and restores it: only the slots that differ are written, live through the helper,
  through the player file or the console, and what the player carried before is kept as a snapshot too.

### Changed

- Licensed under the GNU General Public License v3.0 (`GPL-3.0-only`).
- Content browser, "all stores": one search across every store, as one list of projects. A project in several
  stores (Simple Voice Chat on Modrinth and Hangar) is one card with the stores as chips; Install takes it from the
  installed store, else the one that installs from the panel for this server (Modrinth, Hangar, CurseForge,
  SpigotMC). Names match without SpigotMC's taglines ("Skoice: Proximity Voice Chat"); a name by two different
  authors stays two cards. Each store's result count leads to its own list; three rows, then "Show all".
- Content browser: every card says whether it is made for this server's Minecraft version ("✓ 26.3", or "Up to
  1.21.4" when it isn't); SpigotMC's self-reported tested versions only count when they match.
- Content browser: a store's list loads more as it scrolls (was pages); a project's page loads while the pointer
  rests on its card, so it opens at once.
- Content: identifying installed files (Wings hashing every jar, then the stores) happens once while the folder
  stays the same, instead of on every search: "all stores" asked for it four times at once. Requests for the same
  store answer wait for one fetch, and an expired search shows its last results at once while a fresh one loads
  in the background.

- Needs Calagopus Panel 1.2.6 or newer, which changed how a server is synced after an update (the extension did not
  build on 1.2.6). Also builds on 1.2.7, which dropped the YAML library from the panel's shared dependencies.
- Faster loading: item models bring their textures in the same answer, layers and trim palettes load at once,
  the game font is one request, and a page's code, module check and texture packs load at the same time.
- More space between the files of the config editor and the worlds of the World Manager.
- The Environment filter (client/server) only shows for mods.
- World Manager without a world (a new server, or its world was deleted): it offers to create the main world (name,
  seed and world type go into `server.properties` and the server starts and generates it) or to import one as the
  main world; it was an error message before.
- Map: tiles render about 8 times faster (1.8 s → 0.2 s for a full region): blocks are read straight from the
  packed section data and only for the sections a column reaches, block colours are looked up once per section
  palette, and chunks are parsed one at a time instead of all at once. Flowers, grass and other small plants are drawn
  as the ground they grow on, like the game's own maps, instead of speckling meadows and forests (existing tiles
  render again once).
- Statistics: the general list is grouped by unit (distances, times, damage, counts), each with its own bar scale,
  so a distance in centimetres no longer dwarfs a count. "Distance walked" became "Distance on foot" and adds
  crouching and walking on and under water to walking and sprinting.
- Location tab: the map is as tall as the cards beside it.
- Quick Settings: the cards stack in two independent columns (a short card left a gap below it); fields side by side
  show their explanation below them, so they line up; the colour-code hint sits under the MOTD field instead of
  under the font switch; without an icon, the server icon shows the game's default one (as the preview does).
- Server information: the full SHA-256 of the server jar in a tooltip, with a copy button; the TPS badge says which
  periods its values cover.
- Content: the "all stores" view shows full rows of results (a single card no longer sits alone on a second row);
  on Installed, enable, store page and remove sit at the right edge of every row, in the same place with or without
  an update or a store page.
- Server Version: software without build dates (Fabric, Quilt, Legacy Fabric) says so, so every card's footer has the
  same height.
- Configs: number, choice and text fields have one width, so the value column lines up.
- Content, installed: the plugins, mods and datapacks are cards in a grid like the store results (several per row on
  wide screens), the description shows two lines, and the update, enable, store page and remove controls sit at the
  bottom of each card.
- Motion follows the system's "reduce motion" setting: the enchantment glint stands still, the 3D player model stops
  its idle swing, map heads and the followed view jump instead of gliding, and the map's player panel appears
  without sliding. The model's animation also pauses while it is scrolled out of view.
- The live stream closes while the panel is in a background tab (the server stops sending positions nobody sees)
  and opens again, with the current state, when the tab is shown.
- Store descriptions: embedded videos load when they come near, and videos only fetch their first frame until
  played.
- Container tabs (shulker boxes, bundles) and pinned chat conversations close with Delete or a middle click; the ×
  is no longer a button inside the tab, which screen readers announced as a control within a control.

### Fixed

- Players: "last seen" is the same in the player list and on the player's page (the latest of the last login, the
  last time the panel saw the player online and the game's logout time); the list showed the login time.
- Overview: Saturation's explanation moved into a tooltip, so its field lines up with Health and Hunger.
- Location tab: the "Teleport here" buttons of the respawn point and the last death were cut off.
- Resource pack: the form's second button is Reset (like every other form) instead of a second Refresh, and a prompt
  saved as a JSON string no longer counts as an unsaved change.
- Worlds and Configs: "1 player(s)", "change(s)" and "world(s)" read as proper singular and plural.
- Inventory: the inventory and the ender chest are centred in their card again (they sat at the left edge), and Give
  item / Clear line up with the card.
- Overview: live updates (saturation, hunger, …) no longer flash the Apply and Reset buttons for a frame, which made
  the cards below jump on every update.

- Content updates offer the newest release again when a project renames its jar (Orebfuscator 5.6.2:
  `orebfuscator-plugin-…` → `orebfuscator-bukkit-…`) or adds a loader: the file name and loaders only choose between
  the files of one release now, they no longer filter out newer releases. An update is never an older version
  number (fixes for an older line uploaded after a newer release).
- Hangar: a version released after the version list was cached is found for the update and recognized once installed.
- Typing Japanese, Chinese or Korean with an input method: confirming a word with Enter no longer sends the chat
  message, picks the first item in the item picker or adds a half-typed player to a list (also in Safari).
- Screen readers name inventory slots by the item's name (or custom name) instead of its id.
- Player actions: buttons disabled with a reason (only while online, needs the helper) fill their column like the
  others; the panel's tooltip made them as narrow as their text. The reason also shows when such a button is tapped
  on a phone or focused with the keyboard.
- Server Version release dates and changelog dates use the panel's language like every other date (they used the
  browser's).

- New server permissions `mc-manager.worlds` and `mc-manager.versions` split out of `mc-manager.settings` so subusers
  can change quick settings without gaining world deletion or server version switching. Destructive world actions
  (delete, recreate, replace main world, remove datapack) also check `files.delete`, hosting a resource pack checks
  `files.read-content`, saving item templates checks `mc-manager.players-inventory`, pre-generating chunks checks
  `mc-manager.settings`, and switching Docker images or startup commands checks `startup.docker-image` /
  `startup.command`.
- Security and isolation: subuser `ignored_files` now apply to all file reads, map tiles, world downloads, content
  listings and live streams; console command injection via teleport dimensions, effects, items or control characters is
  blocked; outbound downloads honor `APP_BLOCKED_CIDRS` and validate archives; hosted resource pack deletion is strictly
  scoped to each server's storage prefix and verifies `pack.mcmeta`; modpack overrides cannot overwrite server root
  configs, jars, scripts or the helper; hidden software types are enforced across all version endpoints; panel-side NBT,
  SNBT, font, zip and `player_live` inputs have strict depth, allocation and rate limits.
- Reliability and data safety: helper bridge requests are multiplexed per server with per-request timeouts and explicit
  error codes so slow requests no longer stall others or run twice; live-stream pollers stop promptly when clients
  disconnect and are capped per server; inventory edits use slot fingerprints (`409 Conflict`) to refuse stale writes
  and preserve all unmanaged NBT components when editing shulker boxes or bundles; modpack and version installs stage
  and verify downloads before touching existing files; modpack updates and removals never delete whole folders like
  `config/`; world, version and modpack jobs share a single exclusive per-server lock with panic-safe cleanup and
  timeouts; `ops.json`, `whitelist.json` and ban lists refuse corrupt reads instead of wiping lists; old versions
  preserve numeric effects, numeric dimensions, `FallDistance`, 1.13 lore, legacy bundles and 1.21.5+ literal string
  names (such as `"1"` or `"true"`).
- Helper plugin and mods: Bukkit opens `.mcmanager.sock` in the server root even with custom `world-container`; mute
  and freeze cover namespaced commands, aliases, signs, books, anvils, ender pearls, chorus fruit, teleports and
  portals; helper mods apply live inventory edits directly on the server thread instead of a file save/load round trip
  and kill players properly at 0 health; state files write atomically; Fabric mixins degrade gracefully with a warning
  instead of blocking server startup; proxy `/panelreply` forwards to backend servers when no proxy conversation is
  active; 4 Hz map position polling uses a minimal payload.
- Frontend: error boundaries isolate render failures per page and item slot; malformed text components no longer crash
  the UI; switching players resets detail state cleanly; dirty forms across Configs, Quick Settings, Worlds, Resource
  Pack and Server Lists are protected against background refetches with a reload banner; live streams reconnect with
  backoff; chat polling pauses in hidden tabs and keeps dismissed conversations closed; map tiles retry after transient
  errors and panning no longer snaps back on live movement; local date bucketing in history charts; fullscreen video
  embeds; keyboard slot moves and accessibility improvements; bounded texture, font and model caches.
- Database: inventory snapshots store `item_count` and `data_version` (listing no longer reads multi-megabyte blobs),
  `player_live` prunes stale rows and old IPs, and migration `20261124000000_player_live` no longer drops an existing
  table.

## [0.7.0] - 2026-10-15

### Added

- Config editor (new sidebar entry **Configs**): server, plugin and mod configs in a file browser. Known server
  configs (`server.properties`, `bukkit.yml`, `spigot.yml`, Paper, Purpur, `velocity.toml`) open as settings with
  descriptions, choices and limits; changes keep comments and layout. The defaults of the exact server build come
  from mcjars.app: changed settings are marked, can be reset, and a diff shows every difference. Every config also
  opens as text (syntax checked before saving, refused when the file changed meanwhile), `.dat` files as an NBT tree.
- Worlds: size and last played; download as a zip (saved first); import from an archive as a new world (Spigot/Paper
  with the helper, while it runs, also its nether and end) or in place of the main world (backup kept, restored on
  failure). Worlds saved by a newer version are refused; resource packs inside are kept for hosting.
- Modpacks from Modrinth (`.mrpack`) and CurseForge (server packs used when published): files checked against the
  pack's hashes, client-only mods left out, overrides merged, the previous pack's files removed on updates.
- Changelogs of the versions between the installed and the new one, for every update.
- Resource pack section in Quick Settings: preview of the server's pack (icon, description, format, size, SHA-1
  check), its settings, and hosting a pack from the server's files in the panel's assets.
- Datapacks of other worlds (not loaded by Spigot/Paper) can be moved to the main world.
- Bulk actions on players and broadcasts (message, title, action bar) to everyone online; whitelisting several
  names at once; action bar messages for single players.
- Admin settings: switch modules off, and choose which eggs get the Minecraft section (auto, allow list, block list).
- Server Version page: every server software from mcjars.app, their versions and builds (with
  change notes), the running build and newer ones; installing a build stops the server, runs its install steps,
  switches the Docker image to the build's Java version, can accept the EULA or start clean, and starts the server
  again. Admins can hide software and assign an egg per software.
- Quick Settings are split into tabs: settings, resource pack, server information.
- New permission `mc-manager.configs`.
- Heal, feed and clear effects also work on offline players (in their saved data, applied when they join), one
  at a time or as bulk actions.

### Changed

- Quick Settings are grouped into cards (general, gameplay, world, access, distances); the card that only linked to
  the Worlds page is gone, the server information is below.
- The helper plugin and mod save worlds through the game's API before a download (`server.save`).
- Phones: the config editor shows the file list or the open file (with a way back), setting rows put their control
  below the text when both don't fit, long URLs wrap.
- Larger text throughout the extension: secondary text is 14px instead of 12px, small text 15px, and the Server
  Version page uses headings for the software names and the running build.
- Content no longer installs worlds.

### Fixed

- Moving files on the server reported success when Wings skipped the move (the target existed).
- Bedrock eggs whose names contain "Minecraft" no longer get the Minecraft section.
- Compiled class files were tracked in the repository.
- Choosing a bulk action on phones (the list opened off-screen and zoomed the page out).

## [0.6.0] - 2026-10-14

### Added

- The helper plugin runs on every Bukkit server from 1.8.8 to 26.x (Spigot, Paper and forks), on Java 8 and
  newer: one jar, newer APIs only where the server has them, item NBT through Item-NBT-API before Paper's item
  serialization, unix sockets through junixsocket before Java 16.
- The helper plugin also runs on BungeeCord and Waterfall (players, chat and private messages, kick, message,
  title, send to server, history), and Quick Settings edits their `config.yml` (options, servers, connection order).
- The helper mod for every Minecraft version from 1.20.1 to 26.3 on Fabric/Quilt, Forge and NeoForge, and for
  1.16.5–1.19.4 on Fabric and 1.16.5, 1.18.2 and 1.19.2 on Forge: 53 jars, each for its version range, from one
  source. The mod now also changes bans, ops, the whitelist, server settings, time, weather, spawn, the world
  border, game rules and datapacks, and kicks everyone before a world is recreated, all through the game's API.

- Minecraft 1.8–1.12 in the panel: old items (ids with damage values, numeric enchantments, potions and spawn
  eggs by damage value, § names) are shown as the items they became in 1.13 and written back in the old format;
  old chunks on the map, old statistics, the achievements of 1.8–1.11 as their own tree, difficulty and game mode
  as numbers in `server.properties`, superflat presets and world types in the old formats. The tables come from
  the game's own data fixers. These versions are drawn with 1.13.2's textures (still the old look).
- GUI images (hearts, hunger, armor, air, the XP bar, empty armor slots, advancement frames and tabs) for every
  version before 1.20.2, cut out of the old shared sheets.
- Spawn eggs have their colours on versions before 1.21.5 (they were white).

### Changed

- With the helper plugin, settings change through the Bukkit API instead of console commands: Quick Settings
  (difficulty, default game mode, whitelist, PvP, max players, view and simulation distance, MOTD, spawn
  protection, idle timeout, mob spawning), time, weather, world spawn and border, game rules (per world),
  datapacks (Paper), kicking everyone before a world is recreated, chat messages, titles, op and whitelist.
  Commands are left only as the fallback without the plugin.

### Fixed

- Extra worlds made by the panel on old servers show up at once (saved right away), nether/end extra worlds of
  old Bukkit servers have the right type, and deleting a world waits until old servers stopped writing it.
- The helper plugin and Velocity plugin never answered requests on Java 16–20 (Paper 1.17–1.20.4 on Java 17):
  reading and writing the panel's socket waited on each other.

## [0.5.1] - 2026-10-13

### Added

- Worlds: create new worlds, delete worlds and recreate them, while the server runs (with the helper plugin).
  - Generation like the game's world creation: default, superflat, large biomes or amplified, with or without
    structures, and the singleplayer superflat presets (Classic Flat, Tunnelers' Dream, Water World, Overworld,
    Snowy Kingdom, Bottomless Pit, Desert, Redstone Ready, The Void).
  - Each world shows its seed (copyable); a new seed can be typed (text seeds become numbers like in the game),
    rolled, or kept when recreating. Seeds can be changed directly while the server is stopped.
  - Deleting or recreating a loaded world first kicks everyone in it and unloads it. The main world can't be
    unloaded while a Bukkit/Paper server runs (the server refuses), so recreating it kicks everyone, stops the
    server, clears the world (players' data can be kept), writes the new generation settings and starts it again,
    with the progress shown on the page.
  - Worlds created in the panel are loaded again on every start.

### Fixed

- The 3D player model draws armor and held items with a depth buffer (WebGL), so shoulder plates no longer cover
  the helmet and swords or shields no longer show through the body while it turns or swings.

## [0.5.0] - 2026-10-13

### Added

- **Worlds** page (World Manager): every world, grouped like the game keeps them (a main world with its nether
  and end; extra Bukkit worlds as their own groups), for the old and the 26.1+ world layout.
  - All game rules, categorized like the game, searchable, with a description each, defaults and a reset per
    rule. Live values through the helper plugin; changes apply in game at once or go into the right file per
    version and world (`level.dat`, `game_rules.dat`, Paper's per-dimension saved data).
  - Sync mode: changes to one world of a group go to all of its worlds.
  - The main world's time, weather, spawn, border and datapacks (turn on/off, remove).
- Private messages: the chat has a tab for the open player and keeps every conversation you wrote in. Players
  answer with `/panelreply` (or the [Reply] button) through the helper plugin or mod.
- Players page on wide screens: the player list and the chat docked on the left, the player on the right (or
  nothing yet). Phones get the chat as a bottom sheet behind a button. The docked list has the right-click / ⋮
  menu too.
- World Map is its own entry in the sidebar.
- Inventory: Give item and Clear left of the open inventory, for the inventory, the ender chest or the open
  shulker box; six template slots per panel user (stored in the panel, on every server); copy and paste of items
  as SNBT (right-click, or Ctrl+C / Ctrl+V on a slot); an item picker with every item as an icon, the game's
  tooltip and search.
- LuckPerms: the rank (the prefix of a player's highest group, with its colours) next to their name. Can be
  turned off in the extension settings.
- General statistics have icons.

### Changed

- Quick Settings keeps the server properties, now with descriptions instead of their keys, and the server icon;
  world settings and game rules moved to Worlds.
- Textures load in batches, so big item grids stay below the panel's rate limit.

### Fixed

- An open shulker box tab closes as soon as the box is moved, removed, placed or replaced.
- After "Update plugin" the banner says to restart the server instead of offering the update again.
- Blocks without an item of their own (carrots, potatoes, beetroots, wall signs, …) showed a missing texture in
  the statistics.
- Bed icons faced the wrong way.

## [0.4.0] - 2026-10-13

### Added

- Players list: "Whitelist player" adds anyone by name, also players who never joined (their uuid comes from Mojang,
  or the offline-mode scheme). Right-click a player (or the ⋮ button) for quick actions: message, title, whitelist,
  operator, kick, ban, and the rest in submenus.
- Show title: subtitle, and optional fade in / stay / fade out times.
- Number fields step up and down with the mouse wheel while they have focus.
- Velocity: Quick Settings edits velocity.toml (MOTD with MiniMessage preview, max players, online mode, forwarding,
  ping passthrough, timeouts, query, …) and the backend servers with their connection order; a running proxy reloads
  at once. Removed servers also leave the forced hosts, so Velocity accepts the file. The helper plugin brings chat to
  proxies (history and talking from the panel).

- Custom content:
  - Mods' own textures, models and translations (from the jars in `mods/`, fetched once in the background and kept
    by hash) are layered below the texture packs, so modded items get their icons and names, also on the map and in
    the item builder's item list.
  - Enchantments of datapacks, plugins and mods: from the server's registry through the helper plugin, otherwise from
    the definitions in the world's datapacks and the mods. Tooltips use their names; the item builder lists them.
  - Items with an `item_model` component (custom items of plugins and resource packs) show that model.
- **Helper mod** for Fabric, Quilt, Forge and NeoForge on Minecraft 26.1, 26.2 and 26.3 (server-side only, no
  other mods needed). One click installs the jar for the server's loader and Minecraft version. It brings live
  players, editing of online players (health, hunger, game mode, inventories), chat in both directions, titles and
  the enchantment registry.

### Changed

- Player page: the HUD bars sit under the 3D model; Vitals stay on the right with Player and Moderation below,
  grouped into communication, health, movement, access, restrictions and punishments.
- Proxies don't show what they can't do (World Map; Chat without the plugin; game rules), and show the proxy's
  version instead of a Minecraft version.

### Fixed

- Quilt servers were detected as Vanilla (the Quilt launcher wraps the vanilla jar that mcjars knows).
- Modded items whose model is the mod's own model type showed no icon; they fall back to their base model or its
  particle texture.
- Players who were only whitelisted showed a "last played" time (the user cache lists them too), and the time
  estimated from the user cache could lie an hour in the future around daylight saving changes.

## [0.3.0] - 2026-10-13

### Fixed (after the first 0.3.0 build)

- The item builder's enchantment, potion effect and armor trim lists were empty (the game's language keys were
  filtered by a miscounted prefix).
- SpigotMC search showed only two or three pages: Spiget's real total (`X-Total`) is used now.
- "Hide installed" made pages overlap (duplicates, broken paging) on every store; it now hides installed projects
  from the requested page.
- Plugin and mod files' own metadata (name, version, platform) was never read on real nodes, because Wings refuses
  to show the contents of archives; jars and zips are read through a signed Wings download now. With it, projects
  are marked as installed in every store by their plugin name too (SpigotMC, or a file identified on another
  store), with their file and version.
- SpigotMC filters: category (grouped by resource type), search in name or description, tested on the server's
  version, show premium, and sorting by rating.
- The filter panel looks the same for every store: switches first, then dropdowns (Modrinth's categories and
  loaders are multi-select dropdowns instead of long checkbox lists).

### Added

- **Content** in the server's Minecraft section: plugins, mods and datapacks (whatever the server runs).
  - Browse Modrinth, Hangar, CurseForge and SpigotMC. The search covers every store at once with the results
    grouped by store, or one store with its own filters (Modrinth: categories, loaders, game version, client/server
    environment, open source, hide installed, show unsupported).
  - Installed projects are marked in the results. Install picks the newest compatible release and the file for the
    server's own loader (Paper before Spigot before Bukkit, Folia only Folia builds), with required dependencies.
    A confirmation lists every file.
  - Installed tab: every file with its store, version and updates, enable/disable (`.disabled`), remove, update one
    or all. Files are identified by hash (Modrinth SHA-1, Hangar SHA-256, CurseForge fingerprint), and updates stay
    on the same variant: a Paper build is never replaced by the Spigot build of the same or a newer version.
  - Settings: override the detected server software and Minecraft version (also used by the rest of the
    extension), and a CurseForge API key per server (stored encrypted).
- Quick Settings **World** card: time of day, weather, world spawn, world border (center, size, shrink/grow time,
  damage, warnings) and the server icon (any image, scaled to 64×64). Live through commands while the server runs;
  spawn and border are written to the world files of a stopped server, for every world format.
- Player overview: a remembered switch to show armor and held items on the 3D model.
- The helper plugin banner can be closed; it stays closed until the browser is closed (a newer plugin shows again).
  It is a single slim line on desktop (the full explanation on hover) and a compact two-line bar on phones, and it
  notices by itself when the plugin starts answering (installed and restarted, updated, server back up).
- Content settings: the install folder of plugins, mods and datapacks can be changed per server.
- In search results and project pages, "Installed" is a button that turns into "Remove" on hover (first tap on
  phones).
- Forge/NeoForge servers with Bukkit plugin support (Magma, Mohist, Arclight, Youer) are recognised from their files
  too, and get Plugins and Mods; Magma is in the software override list.
- Install and Update act right away: the recommended version (or the one picked in the version list) with its
  required dependencies, no second confirmation.
- Detection of Fabric, Quilt, Forge and NeoForge servers from their files, and the Minecraft version from
  `versions/` as a last resort.

### Changed

- Held flat items have thickness like in game (side faces along the pixel edges) instead of looking like paper.
- World map: tiles are drawn on one canvas and load from the middle of the view outwards, a few at a time; tiles
  scrolled out of view are cancelled, zoomed out the server sends smaller tiles, decoded images are capped in
  memory. The server renders at most a few regions at once, serves cached tiles without asking Wings and reuses
  folder listings, so big maps no longer slow the panel down.
- Vanilla commands go out as `minecraft:<command>` on Spigot/Paper servers (console fallbacks and the helper
  plugin), so plugins that replace `/gamemode`, `/tp`, … can't break them.
- Without the helper plugin, online players are found through Query (`enable-query=true`) or `/list uuids` when
  the status ping doesn't list everyone; the world map shows online players at their last saved position even
  with "Show offline players" off.
- Turning off user texture packs in the admin settings deletes every user's own packs (after a confirmation; the
  panel defaults stay), and the account sidebar hides Texture Packs when there is nothing to manage.

## [0.2.2] - 2026-10-12

### Fixed

- Panel chat messages showed in aqua in game: the `[Panel]` tag's colour carried over to the message, which is
  white now.
- Your own chat messages appear in the Chat tab immediately instead of with the next refresh.
- The advancement page ends with the browser window instead of growing past it (compact progress row,
  the window takes the remaining height).
- Advancement popups had visible cut lines from CSS border-image scaling; the boxes are drawn on a canvas now.
  Descriptions use the space next to the node before wrapping (the game wraps at the title's width).
- ß, umlauts, accented letters, € and Cyrillic were drawn with the wrong glyphs in the game-font previews: the font
  is now read from `font/default.json` (all bitmap sheets with their character tables, heights and ascents, space
  widths), so resource-pack fonts apply too.

## [0.2.1] - 2026-10-12

### Fixed

- Colour codes in panel chat messages were sent as plain text: servers kept a 0.2.0 plugin built before
  formatted chat, and the panel didn't offer the update because the version number was the same. The plugin now
  reports the SHA-256 of its jar and the panel offers an update whenever the build differs.
- The Chat tab shows panel messages with their formatting (and `§` codes in player messages).

## [0.2.0] - 2026-10-12

### Added

- Players page with tabs: the player list, the World Map and a Chat tab. Chat shows what players say and lets
  panel users talk as themselves (`[Panel] <name>`); live with the helper plugin, otherwise from the server log.
- World Map: clicking a player opens a side panel (bottom sheet on phones) with position, the game's health,
  hunger, armor and XP bars, and teleporting to a typed or clicked spot. Without a Y, players land on the
  highest block (from the plugin or the region files).
- Fresh worlds that nobody has joined yet: the plugin generates the spawn area (view distance) for the map.
- Quick Settings page: common server.properties keys and game rules (all world formats: legacy `GameRules`,
  1.21.11 `game_rules`, 26.x `game_rules.dat`), applied live where the game has a command, with restart button;
  plus the server, plugin, performance and world information that used to be on the Overview page.
- On wide screens the player list stays docked next to a player's page.
- Player actions are buttons on the Overview tab instead of a menu.
- Advancements: zoom with the mouse wheel or two fingers; the screen uses the full height.
- Sorting the player list by last played, last updated (player file) and operators.
- Online players with the plugin: changes it has no direct handler for go through the player file and
  `loadData()`.
- New permissions `mc-manager.chat` and `mc-manager.settings`.
- The inventory's 3D player model shows worn armor (dyed leather included), the held item, the off-hand item and
  blocks or skulls worn on the head, with armor trims (palette-recoloured, `_darker` variants included) and the
  animated enchantment glint on enchanted armor and items.
- Advancements screen in the game's style: tabs, connecting paths, drag to pan; a readable details dialog on
  touch and narrow screens.
- Pinch zoom on the world map.
- Texture packs: users upload their own resource packs (e.g. Faithful 32x/64x) on a new Texture Packs page, only
  they see them; admins set panel-wide defaults that users can switch off. Stored in the database (migration
  `20261013000000_texture_packs`), uploaded in chunks.

### Changed

- Text formatting: names, lore, messages, titles and panel chat take `&`/`§` colour codes (including `&#RRGGBB`)
  and, on Paper and its forks, MiniMessage tags (`<red>`, `<bold>`, `<gradient:…>`, `<rainbow>`), with a preview;
  the MOTD takes `&` codes.
- The Players page keeps its header and tabs while a player is open; the docked list has the filter and sort.
- Inventories grow with the available space (up to 1.6×); buttons sit on the left; Ctrl+S saves the vitals, the item
  builder and Quick Settings.
- Dates, times and numbers follow the panel language; the map remembers "show offline players".

- Texture packs moved to the account settings (their own "Minecraft" section in the sidebar).
- Live player data refreshes every second (the list every two seconds); fields being edited keep their value.
- The Overview and World Map entries were folded into Players and Quick Settings; old links redirect.
- The Attributes table was removed from the player overview.

### Fixed

- The dragon head rendered as soul sand (its item model's particle texture); it now uses the dragon head model.
- Saturation edits on online players looked unapplied: the form now follows the live values after applying, and
  saturation is limited to the hunger level like in the game.

- Advancement popups wrap the description like the game instead of overflowing.
- The armor bar is shown for offline players (computed from what they wear) and sits above the health bar.
- The hunger bar followed the pointer the wrong way; the XP bar fill is cut off instead of squashed.
- Dragging the 3D player model rotates it the way the pointer moves.
- Effect inputs fit on phones; slider labels no longer touch the card edge.
- Shields, beds (before and after 26.3), chests and decorated pots (with sherd patterns) render like in the game.
- Item counts are smaller and sit in the slot's bottom-right corner; models may overflow the slot like in game.
- Block icons were mirrored (furnace fronts now face left).
- World map tiles stretched vertically when zooming; advancement icons were stretched.
- Inventory, HUD bars and XP bar scale down to fit phone screens.
- High-resolution textures: font glyph spacing and advancement window/popup borders no longer depend on the texture
  size.

## [0.1.0] - 2026-10-12

### Added

- "Minecraft" section in the server sidebar with Overview, Players and World Map.
- Server identification by jar hash via mcjars.app, with `level.dat` and helper plugin fallbacks.
- Player manager: list, player page with overview (3D skin, editable HUD bars, game mode, abilities, effects,
  attributes), inventory and ender chest editing with drag & drop, shulker box and bundle tabs, item builder,
  statistics, advancements, location with teleport, history, staff notes and moderation actions.
- Item, block and text rendering from the game's own assets, with the server resource pack layered on top.
- World map rendered from region files (1.13 – 26.x chunk formats).
- Support for both world layouts: up to 1.21.11 and 26.1+.
- Helper plugin for Spigot/Paper/Folia (1.18+) and Velocity (3.3+), installable from the panel, connected through a
  Wings socket tunnel.
