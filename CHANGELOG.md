# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- The inventory's 3D player model shows worn armor (dyed leather included), the held item, the off-hand item and
  blocks or skulls worn on the head, with armor trims (palette-recoloured, `_darker` variants included) and the
  animated enchantment glint on enchanted armor and items.
- Advancements screen in the game's style: tabs, connecting paths, drag to pan; a readable details dialog on
  touch and narrow screens.
- Pinch zoom on the world map.
- Texture packs: users upload their own resource packs (e.g. Faithful 32x/64x) on a new Texture Packs page, only
  they see them; admins set panel-wide defaults that users can switch off. Stored in the database (migration
  `20261013000000_texture_packs`), uploaded in chunks.

### Fixed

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
