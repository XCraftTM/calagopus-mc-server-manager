# Roadmap

The sidebar section **Minecraft** is built to grow. Done so far: **Overview**, **Players**, **World Map**.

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
- [ ] Inventory snapshots / rollback (store a copy before every edit, restore with one click)
- [ ] "Compare" two players' stats, leaderboards per statistic
- [ ] Offline player search by name history (Mojang name lookups)
- [ ] Bulk actions on the player list (whitelist several, kick all, message all)
- [ ] Live chat log and chat as console, per player chat history (opt-in, privacy)
- [ ] Alt-account detection by shared IPs (moderators only)
- [ ] Recipe book editor, scoreboard/team membership, attribute editor
- [ ] Bedrock (Geyser/Floodgate) players: show the platform and the Xbox gamertag

## Content

- [ ] Installed plugins / mods / datapacks with versions, enable/disable (rename to `.disabled`)
- [ ] Update checks against Modrinth / Hangar / SpigotMC / CurseForge by jar hash
- [ ] One-click install from Modrinth and Hangar with dependency resolution
- [ ] Datapack manager per world, resource pack preview from `server.properties`

## Configs

- [ ] Typed editors for `server.properties`, `bukkit.yml`, `spigot.yml`, `paper-global.yml`,
      `paper-world-defaults.yml`, `velocity.toml`, `purpur.yml` with descriptions, defaults and
      validation per version
- [ ] Diff against the defaults of the detected version (from mcjars.app config data)
- [ ] Gamerules editor (live through the plugin, otherwise `level.dat`)

## Quick Settings

- [ ] Difficulty, game mode, PvP, whitelist, max players, MOTD (with the game's text renderer),
      view/simulation distance, server icon upload with preview
- [ ] Time and weather control, world border, spawn point

## Worlds

- [ ] World list with size, seed, last played; download, reset, import
- [ ] Map: biome and height views, chunk/region boundaries, prune unused chunks (by InhabitedTime)
- [ ] Entity and tile-entity counts per chunk (lag finder), loaded chunks heat map via the plugin

## Performance

- [ ] TPS/MSPT history charts from the plugin, per-world entity counts
- [ ] spark profiler integration (start/stop, link to the report)

## Plugin

- [ ] Optional push channel for instant updates (events over the socket instead of polling)
- [ ] BungeeCord/Waterfall support
- [ ] Fabric / NeoForge companion mod with the same protocol
