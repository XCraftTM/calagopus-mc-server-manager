package dev.xcrafttm.mcmanager.bukkit.modern;

import org.bukkit.Bukkit;
import org.bukkit.Keyed;
import org.bukkit.Location;
import org.bukkit.NamespacedKey;
import org.bukkit.World;
import org.bukkit.attribute.Attribute;
import org.bukkit.attribute.AttributeInstance;
import org.bukkit.attribute.AttributeModifier;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemStack;
import org.bukkit.potion.PotionEffect;
import org.bukkit.potion.PotionEffectType;

import java.net.URL;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.CompletableFuture;

/**
 * Bukkit API that is newer than 1.8.8. Callers check the version (or catch {@link LinkageError})
 * first; nothing here is touched on servers that don't have it. The `compatCheck` build task
 * makes sure the rest of the plugin only uses the 1.8.8 API directly.
 */
public final class Modern {
    private Modern() {
    }

    /** 1.13+: namespaced ids of materials, enchantments, effects, advancements. */
    public static String key(Object keyed) {
        return ((Keyed) keyed).getKey().toString();
    }

    /** Paper 1.16.5+ (Spigot 1.20.5+): a world's dimension key. */
    public static String worldKey(World w) {
        NamespacedKey k = w.getKey();
        return k == null ? null : k.toString();
    }

    /** Paper 26.x keeps a level's extra dimensions in {@code <level>/dimensions/<ns>/<key>}. */
    public static Path dimensionFolder(Path mainFolder, World w) {
        NamespacedKey k = w.getKey();
        return mainFolder.resolve("dimensions").resolve(k.getNamespace()).resolve(k.getKey()).normalize();
    }

    /** 1.18.1+ */
    public static String skin(Player p) {
        URL url = p.getPlayerProfile().getTextures().getSkin();
        return url == null ? null : url.toString();
    }

    /** 1.9+ */
    public static boolean gliding(Player p) {
        return p.isGliding();
    }

    /** 1.9+ (Entity#isInvulnerable 1.9.4+) */
    public static boolean invulnerable(Player p) {
        return p.isInvulnerable();
    }

    public static void setInvulnerable(Player p, boolean value) {
        p.setInvulnerable(value);
    }

    /** 1.15+ */
    public static double absorption(Player p) {
        return p.getAbsorptionAmount();
    }

    public static void setAbsorption(Player p, double value) {
        p.setAbsorptionAmount(value);
    }

    /** 1.12+ */
    public static String locale(Player p) {
        return p.getLocale();
    }

    /** Paper 1.13+ */
    public static String previousGameMode(Player p) {
        return p.getPreviousGameMode() == null ? null : p.getPreviousGameMode().name().toLowerCase(Locale.ROOT);
    }

    /** 1.19+ */
    public static Location lastDeath(Player p) {
        return p.getLastDeathLocation();
    }

    /** 1.16+ */
    public static int recipeCount(Player p) {
        return p.getDiscoveredRecipes().size();
    }

    /** 1.9+: the 36 inventory slots (1.8's getContents is just those). */
    public static ItemStack[] storage(Player p) {
        return p.getInventory().getStorageContents();
    }

    /** 1.9+ */
    public static ItemStack offhand(Player p) {
        return p.getInventory().getItemInOffHand();
    }

    public static void setOffhand(Player p, ItemStack item) {
        p.getInventory().setItemInOffHand(item);
    }

    /** 1.14+ */
    public static boolean effectIcon(PotionEffect e) {
        return e.hasIcon();
    }

    /** 1.14+ */
    public static PotionEffect effect(PotionEffectType type, int duration, int amplifier, boolean ambient, boolean particles, boolean icon) {
        return new PotionEffect(type, duration, amplifier, ambient, particles, icon);
    }

    /** 1.18+ */
    @SuppressWarnings("deprecation")
    public static PotionEffectType effectByKey(String id) {
        NamespacedKey key = NamespacedKey.fromString(id.toLowerCase(Locale.ROOT));
        return key == null ? null : PotionEffectType.getByKey(key);
    }

    /** One attribute as the panel shows it. */
    public static final class AttributeValue {
        public String id;
        public double base, value;
        public final List<String[]> modifiers = new ArrayList<>();
    }

    /** 1.9+: every attribute the player has (registry on 1.16+, the enum before). */
    public static List<AttributeValue> attributes(Player p) {
        Iterable<Attribute> all;
        try {
            all = org.bukkit.Registry.ATTRIBUTE;
        } catch (LinkageError e) {
            List<Attribute> list = new ArrayList<>();
            for (Attribute a : Attribute.values()) list.add(a);
            all = list;
        }
        List<AttributeValue> out = new ArrayList<>();
        for (Attribute a : all) {
            AttributeInstance inst = p.getAttribute(a);
            if (inst == null) continue;
            AttributeValue v = new AttributeValue();
            try {
                v.id = a.getKey().toString().replace("generic.", "").replace("player.", "");
            } catch (LinkageError e) {
                // 1.9–1.15: GENERIC_MAX_HEALTH
                v.id = "minecraft:" + ((Enum<?>) (Object) a).name().toLowerCase(Locale.ROOT).replaceFirst("^(generic|player|horse|zombie)_", "");
            }
            v.base = inst.getBaseValue();
            v.value = inst.getValue();
            for (AttributeModifier m : inst.getModifiers()) {
                String op;
                switch (m.getOperation()) {
                    case ADD_SCALAR:
                        op = "add_multiplied_base";
                        break;
                    case MULTIPLY_SCALAR_1:
                        op = "add_multiplied_total";
                        break;
                    default:
                        op = "add_value";
                }
                v.modifiers.add(new String[] {m.getName(), String.valueOf(m.getAmount()), op});
            }
            out.add(v);
        }
        return out;
    }

    /** One enchantment of the server's registry. */
    public static final class EnchantmentInfo {
        public String id;
        public int maxLevel;
        /** the name as a JSON text component (Paper 1.21+) */
        public String nameJson;
    }

    /** 1.13+: every enchantment with its namespaced id (the registry on 1.14+). */
    public static List<EnchantmentInfo> enchantments() {
        Iterable<org.bukkit.enchantments.Enchantment> all;
        try {
            all = org.bukkit.Registry.ENCHANTMENT;
        } catch (LinkageError e) {
            List<org.bukkit.enchantments.Enchantment> list = new ArrayList<>();
            for (org.bukkit.enchantments.Enchantment x : org.bukkit.enchantments.Enchantment.values()) list.add(x);
            all = list;
        }
        List<EnchantmentInfo> out = new ArrayList<>();
        for (org.bukkit.enchantments.Enchantment e : all) {
            EnchantmentInfo i = new EnchantmentInfo();
            i.id = e.getKey().toString();
            i.maxLevel = e.getMaxLevel();
            try {
                // Paper 1.21+: the name from the enchantment's definition
                Object description = e.getClass().getMethod("description").invoke(e);
                i.nameJson = net.kyori.adventure.text.serializer.gson.GsonComponentSerializer.gson()
                        .serialize((net.kyori.adventure.text.Component) description);
            } catch (Throwable ignored) {
            }
            out.add(i);
        }
        return out;
    }

    /** Spigot 1.18.1+: a profile from the uuid (and the name, where known), without any lookup. */
    @SuppressWarnings("deprecation")
    private static Object profile(java.util.UUID uuid, String name) {
        try {
            // Paper's own profile: what its ban list takes
            return Bukkit.createProfile(uuid, name);
        } catch (LinkageError e) {
            return Bukkit.createPlayerProfile(uuid, name);
        }
    }

    /**
     * 1.20.1+: bans the profile with this uuid (the name ban list of these versions looks the
     * profile up by name, and silently does nothing when it finds none). False when the server
     * made no ban.
     */
    @SuppressWarnings({"unchecked", "rawtypes", "deprecation"})
    public static boolean banProfile(java.util.UUID uuid, String name, String reason, java.util.Date expires, String source) {
        org.bukkit.BanList list = Bukkit.getBanList(org.bukkit.BanList.Type.PROFILE);
        return list.addBan(profile(uuid, name), reason, expires, source) != null;
    }

    /** 1.20.1+ */
    @SuppressWarnings({"unchecked", "rawtypes", "deprecation"})
    public static void pardonProfile(java.util.UUID uuid, String name) {
        org.bukkit.BanList list = Bukkit.getBanList(org.bukkit.BanList.Type.PROFILE);
        list.pardon(profile(uuid, name));
    }

    /** 1.13+ */
    @SuppressWarnings("deprecation")
    public static Integer dataVersion() {
        return Bukkit.getUnsafe().getDataVersion();
    }

    /** 1.13.1+ */
    public static boolean chunkGenerated(World w, int x, int z) {
        return w.isChunkGenerated(x, z);
    }

    /** 1.17+ */
    public static int minHeight(World w) {
        return w.getMinHeight();
    }

    /** Paper 1.13+: loads or generates a chunk off the main thread. */
    public static CompletableFuture<?> chunkAsync(World w, int x, int z) {
        return w.getChunkAtAsync(x, z, true);
    }

    /** Paper: required on Folia. */
    public static void teleportAsync(Player p, Location target) {
        p.teleportAsync(target);
    }

    /** Paper 1.16+: an item's complete NBT. */
    public static byte[] itemBytes(ItemStack item) {
        return item.serializeAsBytes();
    }

    public static ItemStack itemFromBytes(byte[] bytes) {
        return ItemStack.deserializeBytes(bytes);
    }

    /** 1.13+ */
    public static String materialKey(ItemStack item) {
        return item.getType().getKey().toString();
    }

    /** 1.13+: a game rule with its typed value; false when the server doesn't know the name. */
    @SuppressWarnings("unchecked")
    public static boolean setGameRule(World w, String name, String value) {
        org.bukkit.GameRule<?> rule = org.bukkit.GameRule.getByName(name);
        if (rule == null) return false;
        if (rule.getType() == Boolean.class) {
            return w.setGameRule((org.bukkit.GameRule<Boolean>) rule, Boolean.parseBoolean(value));
        }
        if (rule.getType() == Integer.class) {
            return w.setGameRule((org.bukkit.GameRule<Integer>) rule, Integer.parseInt(value));
        }
        return false;
    }

    /** Paper 1.19+: turns a datapack on or off; false when Paper doesn't know the pack. */
    public static boolean setDatapack(String id, boolean enable) {
        for (io.papermc.paper.datapack.Datapack pack : Bukkit.getDatapackManager().getPacks()) {
            if (pack.getName().equals(id)) {
                if (pack.isEnabled() != enable) pack.setEnabled(enable);
                return true;
            }
        }
        return false;
    }
}
