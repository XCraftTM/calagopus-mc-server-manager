package dev.xcrafttm.mcmanager.bukkit;

import java.util.HashMap;
import java.util.Locale;
import java.util.Map;

/** Bukkit's own names for effects and enchantments, for servers whose API has no namespaced keys yet. */
final class Legacy {
    private static final Map<String, String> EFFECTS = new HashMap<>();
    private static final Map<String, String> ENCHANTMENTS = new HashMap<>();

    static {
        String[] effects = {
            "SPEED", "speed", "SLOW", "slowness", "FAST_DIGGING", "haste", "SLOW_DIGGING", "mining_fatigue",
            "INCREASE_DAMAGE", "strength", "HEAL", "instant_health", "HARM", "instant_damage", "JUMP", "jump_boost",
            "CONFUSION", "nausea", "REGENERATION", "regeneration", "DAMAGE_RESISTANCE", "resistance",
            "FIRE_RESISTANCE", "fire_resistance", "WATER_BREATHING", "water_breathing", "INVISIBILITY", "invisibility",
            "BLINDNESS", "blindness", "NIGHT_VISION", "night_vision", "HUNGER", "hunger", "WEAKNESS", "weakness",
            "POISON", "poison", "WITHER", "wither", "HEALTH_BOOST", "health_boost", "ABSORPTION", "absorption",
            "SATURATION", "saturation", "GLOWING", "glowing", "LEVITATION", "levitation", "LUCK", "luck",
            "UNLUCK", "unluck", "SLOW_FALLING", "slow_falling", "CONDUIT_POWER", "conduit_power",
            "DOLPHINS_GRACE", "dolphins_grace", "BAD_OMEN", "bad_omen", "HERO_OF_THE_VILLAGE", "hero_of_the_village",
            "DARKNESS", "darkness",
        };
        for (int i = 0; i < effects.length; i += 2) EFFECTS.put(effects[i], effects[i + 1]);
        String[] enchantments = {
            "PROTECTION_ENVIRONMENTAL", "protection", "PROTECTION_FIRE", "fire_protection", "PROTECTION_FALL", "feather_falling",
            "PROTECTION_EXPLOSIONS", "blast_protection", "PROTECTION_PROJECTILE", "projectile_protection", "OXYGEN", "respiration",
            "WATER_WORKER", "aqua_affinity", "THORNS", "thorns", "DEPTH_STRIDER", "depth_strider", "FROST_WALKER", "frost_walker",
            "BINDING_CURSE", "binding_curse", "DAMAGE_ALL", "sharpness", "DAMAGE_UNDEAD", "smite",
            "DAMAGE_ARTHROPODS", "bane_of_arthropods", "KNOCKBACK", "knockback", "FIRE_ASPECT", "fire_aspect",
            "LOOT_BONUS_MOBS", "looting", "SWEEPING_EDGE", "sweeping", "DIG_SPEED", "efficiency", "SILK_TOUCH", "silk_touch",
            "DURABILITY", "unbreaking", "LOOT_BONUS_BLOCKS", "fortune", "ARROW_DAMAGE", "power", "ARROW_KNOCKBACK", "punch",
            "ARROW_FIRE", "flame", "ARROW_INFINITE", "infinity", "LUCK", "luck_of_the_sea", "LURE", "lure",
            "MENDING", "mending", "VANISHING_CURSE", "vanishing_curse",
        };
        for (int i = 0; i < enchantments.length; i += 2) ENCHANTMENTS.put(enchantments[i], enchantments[i + 1]);
    }

    private Legacy() {
    }

    /** "INCREASE_DAMAGE" → "minecraft:strength" */
    static String effectId(String bukkitName) {
        String id = EFFECTS.get(bukkitName.toUpperCase(Locale.ROOT));
        return "minecraft:" + (id != null ? id : bukkitName.toLowerCase(Locale.ROOT));
    }

    /** "minecraft:strength" → "INCREASE_DAMAGE" */
    static String effectName(String id) {
        String path = id.contains(":") ? id.substring(id.indexOf(':') + 1) : id;
        for (Map.Entry<String, String> e : EFFECTS.entrySet()) if (e.getValue().equals(path)) return e.getKey();
        return path.toUpperCase(Locale.ROOT);
    }

    static String enchantmentId(String bukkitName) {
        String id = ENCHANTMENTS.get(bukkitName.toUpperCase(Locale.ROOT));
        return "minecraft:" + (id != null ? id : bukkitName.toLowerCase(Locale.ROOT));
    }

    /** "GENERIC_MAX_HEALTH" → "max_health" (the panel's attribute ids) */
    static String attributeId(String bukkitName) {
        return bukkitName.toLowerCase(Locale.ROOT).replaceFirst("^(generic|player|horse|zombie)_", "");
    }
}
