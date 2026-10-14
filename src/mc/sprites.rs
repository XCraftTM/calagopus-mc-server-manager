//! GUI sprites before 1.20.2: the game kept them in shared sheets (`gui/icons.png`,
//! `gui/advancements/widgets.png`, `tabs.png`) or as item textures. When a version lacks
//! `gui/sprites/<name>.png`, the sprite is cut out of the old sheet, so the panel can always ask
//! for the 1.20.2+ names.

use super::assets::AssetStack;

const PREFIX: &str = "assets/minecraft/textures/gui/sprites/";

enum Source {
    /// A region of a sheet laid out for 256×256 (high-resolution packs scale it).
    Cut { sheet: &'static str, x: u32, y: u32, w: u32, h: u32 },
    /// Another texture as it is.
    File(&'static str),
    /// Didn't exist before (transparent).
    Empty { w: u32, h: u32 },
}

fn source(name: &str) -> Option<Source> {
    const ICONS: &str = "assets/minecraft/textures/gui/icons.png";
    const WIDGETS: &str = "assets/minecraft/textures/gui/advancements/widgets.png";
    const TABS: &str = "assets/minecraft/textures/gui/advancements/tabs.png";
    let icon = |x, y| Some(Source::Cut { sheet: ICONS, x, y, w: 9, h: 9 });
    match name {
        "hud/heart/container" => icon(16, 0),
        "hud/heart/full" => icon(52, 0),
        "hud/heart/half" => icon(61, 0),
        "hud/heart/hardcore_full" => icon(52, 45),
        "hud/heart/hardcore_half" => icon(61, 45),
        "hud/heart/container_hardcore" => icon(16, 45),
        "hud/armor_empty" => icon(16, 9),
        "hud/armor_half" => icon(25, 9),
        "hud/armor_full" => icon(34, 9),
        "hud/air" => icon(16, 18),
        "hud/air_bursting" => icon(25, 18),
        "hud/air_empty" => Some(Source::Empty { w: 9, h: 9 }),
        "hud/food_empty" => icon(16, 27),
        "hud/food_full" => icon(52, 27),
        "hud/food_half" => icon(61, 27),
        "hud/experience_bar_background" => Some(Source::Cut { sheet: ICONS, x: 0, y: 64, w: 182, h: 5 }),
        "hud/experience_bar_progress" => Some(Source::Cut { sheet: ICONS, x: 0, y: 69, w: 182, h: 5 }),
        "container/slot/helmet" => Some(Source::File("assets/minecraft/textures/item/empty_armor_slot_helmet.png")),
        "container/slot/chestplate" => Some(Source::File("assets/minecraft/textures/item/empty_armor_slot_chestplate.png")),
        "container/slot/leggings" => Some(Source::File("assets/minecraft/textures/item/empty_armor_slot_leggings.png")),
        "container/slot/boots" => Some(Source::File("assets/minecraft/textures/item/empty_armor_slot_boots.png")),
        "container/slot/shield" => Some(Source::File("assets/minecraft/textures/item/empty_armor_slot_shield.png")),
        "advancements/box_obtained" => Some(Source::Cut { sheet: WIDGETS, x: 0, y: 0, w: 200, h: 26 }),
        "advancements/box_unobtained" => Some(Source::Cut { sheet: WIDGETS, x: 0, y: 26, w: 200, h: 26 }),
        "advancements/title_box" => Some(Source::Cut { sheet: WIDGETS, x: 0, y: 52, w: 200, h: 26 }),
        _ => {
            // {task,challenge,goal}_frame_{obtained,unobtained}: 26×26 from row 128
            if let Some(rest) = name.strip_prefix("advancements/") {
                if let Some((kind, state)) = rest.split_once("_frame_") {
                    let x = match kind {
                        "task" => 0,
                        "challenge" => 26,
                        "goal" => 52,
                        _ => return None,
                    };
                    let y = 128 + if state == "obtained" { 0 } else { 26 };
                    return Some(Source::Cut { sheet: WIDGETS, x, y, w: 26, h: 26 });
                }
                // tab_above_{left,middle,right}[_selected]: 28×32, selected one row down
                if let Some(tab) = rest.strip_prefix("tab_above_") {
                    let (pos, selected) = match tab.strip_suffix("_selected") {
                        Some(p) => (p, true),
                        None => (tab, false),
                    };
                    let x = match pos {
                        "left" => 0,
                        "middle" => 28,
                        "right" => 56,
                        _ => return None,
                    };
                    return Some(Source::Cut { sheet: TABS, x, y: if selected { 32 } else { 0 }, w: 28, h: 32 });
                }
            }
            None
        }
    }
}

fn png(img: &image::RgbaImage) -> Option<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// `assets/minecraft/textures/gui/sprites/<name>.png` from an older version's sheets.
pub fn legacy_sprite(stack: &AssetStack, path: &str) -> Option<Vec<u8>> {
    let name = path.strip_prefix(PREFIX)?.strip_suffix(".png")?;
    match source(name)? {
        Source::File(file) => stack.read(file),
        Source::Empty { w, h } => png(&image::RgbaImage::new(w, h)),
        Source::Cut { sheet, x, y, w, h } => {
            let bytes = stack.read(sheet)?;
            let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?.to_rgba8();
            let k = (img.width() / 256).max(1);
            if (x + w) * k > img.width() || (y + h) * k > img.height() {
                return None;
            }
            png(&image::imageops::crop_imm(&img, x * k, y * k, w * k, h * k).to_image())
        }
    }
}
