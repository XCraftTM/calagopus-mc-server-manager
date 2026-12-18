# Roadmap

The sidebar section **Minecraft** is built to grow. Done so far: **Players** (list, World Map, Chat), **Worlds**, **Content**, **Configs**, **Quick Settings**; texture packs in the account settings; module switches and egg selection for admins.

## Players (done in 0.1, ideas for later)

- [x] Player list with live status, filters (online, operators, whitelisted, banned), search, sorting
- [x] Player page: 3D skin, HUD bars with drag-to-edit, game mode, abilities, speeds, effects, attributes
- [x] Inventory, armor, off hand, ender chest; shulker boxes and bundles in their own closeable tabs
- [x] Drag & drop between slots and containers, item builder (name, lore, enchantments, durability,
      dye, potions, trims, raw components, full SNBT), tooltips rendered with the game's font and assets
- [x] Statistics (all categories) and advancements (with the game's titles and icons)
- [x] Location tab with map, respawn point, last death, teleport (also for offline players)
- [x] History (joins, quits, deaths, kills, advancements, …) and a 30-day activity chart
- [x] Moderation: kick, (temp) ban, IP ban, op, whitelist, freeze, mute; staff notes
- [x] Inventory snapshots / rollback (a copy before every edit, kill and restore; preview and restore with one click)
- [ ] "Compare" two players' stats, leaderboards per statistic
- [ ] Offline player search by name history (Mojang name lookups)
- [x] Bulk actions on the player list (whitelist several, kick all, message all, broadcast titles)
- [x] Live chat log and chatting under the panel name
- [ ] Per player chat history (opt-in, privacy)
- [ ] Alt-account detection by shared IPs (moderators only)
- [ ] Recipe book editor, scoreboard/team membership, attribute editor
- [ ] Bedrock (Geyser/Floodgate) players: show the platform and the Xbox gamertag

## Content

- [x] Installed plugins / mods / datapacks with versions, enable/disable (rename to `.disabled`)
- [x] Update checks against Modrinth / Hangar / CurseForge by hash (SpigotMC for files the panel installed)
- [x] One-click install from Modrinth, Hangar, CurseForge and SpigotMC with dependency resolution
- [x] Override of the detected software and Minecraft version
- [x] Datapacks of other worlds than the main one, resource pack preview from `server.properties` and hosting
- [x] Modpacks (Modrinth `.mrpack`, CurseForge) and changelogs between installed and new versions

## Configs

- [x] Typed editors for `server.properties`, `bukkit.yml`, `spigot.yml`, `paper-global.yml`,
      `paper-world-defaults.yml`, `velocity.toml`, `purpur.yml` with descriptions, defaults and
      validation per version
- [x] Diff against the defaults of the detected version (from mcjars.app config data)
- [x] Plugin and mod configs as text, NBT files as a tree
- [x] Common game rules (live through `/gamerule`, otherwise the world files)

## Quick Settings

- [x] Difficulty, game mode, PvP, whitelist, max players, MOTD (with the game's text renderer),
      view/simulation distance, server icon upload with preview
- [x] Time and weather control, world border, spawn point
- [x] Server versions from mcjars.app (install, update, Java image, egg per software)
- [x] Resource pack preview, settings and hosting

## Worlds

- [x] World list with seed; create, delete and recreate worlds (superflat presets, large biomes, amplified)
- [x] World size and last played; download and import
- [x] Map: tiles load from the middle of the view, smaller tiles when zoomed out, limited server-side rendering
- [ ] Map: biome and height views, chunk/region boundaries, prune unused chunks (by InhabitedTime)
- [ ] Entity and tile-entity counts per chunk (lag finder), loaded chunks heat map via the plugin

## Performance

- [ ] TPS/MSPT history charts from the plugin, per-world entity counts
- [ ] spark profiler integration (start/stop, link to the report)

## Plugin

- [ ] Optional push channel for instant updates (events over the socket instead of polling)
- [x] BungeeCord/Waterfall support
- [x] Helper mod for Fabric, Quilt, Forge and NeoForge (every version from 1.20.1, plus 1.16.5–1.19.x) with the same protocol
- [x] Helper plugin for every Bukkit version from 1.8.8; panel support for 1.8–1.12 data
- [ ] Helper mod: join history, freeze, mute, TPS/MSPT and memory like the plugin
- [x] Pumpkin: settings, player lists, worlds, map and installing releases (like a vanilla server without a helper)
- [ ] Pumpkin: a helper plugin for live data and in-game editing
- [x] World Manager: grouped worlds, every game rule with descriptions, sync mode, datapacks
- [x] Private messages with players, LuckPerms ranks, item templates and SNBT copy/paste
