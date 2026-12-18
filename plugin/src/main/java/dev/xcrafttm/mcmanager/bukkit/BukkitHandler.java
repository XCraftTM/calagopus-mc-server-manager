package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import dev.xcrafttm.mcmanager.bukkit.modern.Modern;
import dev.xcrafttm.mcmanager.common.BridgeError;
import dev.xcrafttm.mcmanager.common.BridgeServer;
import org.bukkit.BanList;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.OfflinePlayer;
import org.bukkit.World;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.PlayerInventory;
import org.bukkit.potion.PotionEffect;
import org.bukkit.potion.PotionEffectType;
import org.bukkit.scheduler.BukkitRunnable;
import net.md_5.bungee.api.chat.BaseComponent;

import java.lang.reflect.Method;
import java.net.InetSocketAddress;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.Callable;
import java.util.concurrent.ConcurrentHashMap;

final class BukkitHandler implements BridgeServer.Handler {
    private final McManagerBukkit plugin;
    private final Control control;
    /** When each player was last saved for a read (see {@link #save}). */
    private final Map<UUID, Long> lastSave = new ConcurrentHashMap<>();
    /** A player's respawn point, kept for a moment: asking the server can load a chunk. {time, location or null} */
    private final Map<UUID, Object[]> bedSpawns = new ConcurrentHashMap<>();
    private static final long BED_SPAWN_MS = 15_000;

    BukkitHandler(McManagerBukkit plugin) {
        this.plugin = plugin;
        this.control = new Control(plugin);
    }

    /** A player left: nothing kept about them here is needed any more. */
    void forget(UUID player) {
        lastSave.remove(player);
        bedSpawns.remove(player);
    }

    @Override
    public JsonElement handle(String type, JsonObject req) throws Exception {
        switch (type) {
            case "ping":
                return new JsonObject();
            case "info":
                return Sync.global(plugin, this::info);
            case "players":
                return Sync.global(plugin, () -> players(req.has("minimal") && req.get("minimal").getAsBoolean()));
            case "player":
                return withPlayer(req, this::player);
            case "player.update":
                return withPlayer(req, p -> update(p, req.getAsJsonObject("patch")));
            case "player.inventory":
                return withPlayer(req, p -> inventory(p, req.getAsJsonArray("ops")));
            case "player.save":
                return save(req);
            case "player.load":
                return withPlayer(req, this::load);
            case "player.action":
                return action(req);
            case "chat.history":
                return plugin.chat.since(req.has("since") ? req.get("since").getAsLong() : 0);
            case "chat.send":
                return chatSend(req);
            case "chat.private":
                return chatPrivate(req);
            case "luckperms.lookup":
                return dev.xcrafttm.mcmanager.common.LuckPermsLookup.lookup(req.getAsJsonArray("uuids"), getClass().getClassLoader());
            case "world.surface":
                return surface(req);
            case "world.gamerules":
                return gameRules(req);
            case "world.list":
                return plugin.worlds.list();
            case "world.create":
                return plugin.worlds.create(req);
            case "world.unload":
                return plugin.worlds.unload(req);
            case "world.delete":
                return plugin.worlds.delete(req);
            case "world.recreate":
                return plugin.worlds.recreate(req);
            case "world.pregenerate":
                return pregenerate(req);
            case "world.pregenerate.status":
                return pregenStatus();
            case "server.settings":
                return control.serverSettings(req);
            case "server.kick_all":
                return control.kickAll(req);
            case "server.save":
                return control.saveAll();
            case "world.settings":
                return control.worldSettings(req);
            case "world.gamerules.set":
                return control.setGameRules(req);
            case "world.datapack":
                return control.datapack(req);
            case "registry.enchantments":
                return Sync.global(plugin, this::enchantments);
            default:
                throw BridgeError.unsupported("unknown request type " + type);
        }
    }

    /** Newer API: its value, or the fallback where the server doesn't have it. */
    static <T> T optional(Callable<T> call, T fallback) {
        try {
            T v = call.call();
            return v != null ? v : fallback;
        } catch (Throwable e) {
            return fallback;
        }
    }

    interface PlayerTask {
        JsonElement run(Player p) throws Exception;
    }

    private JsonElement withPlayer(JsonObject req, PlayerTask task) throws Exception {
        UUID uuid = UUID.fromString(req.get("uuid").getAsString());
        Player p = Bukkit.getPlayer(uuid);
        if (p == null || !p.isOnline()) throw new IllegalStateException("player is not online");
        return Sync.entity(plugin, p, () -> task.run(p));
    }

    // ---------------------------------------------------------------- info

    static String dimension(World world) {
        List<World> worlds = Bukkit.getWorlds();
        String main = worlds.isEmpty() ? "world" : worlds.get(0).getName();
        String name = world.getName();
        if (name.equals(main) || name.equals(main + "_nether") || name.equals(main + "_the_end")) {
            switch (world.getEnvironment()) {
                case NETHER:
                    return "minecraft:the_nether";
                case THE_END:
                    return "minecraft:the_end";
                default:
                    return "minecraft:overworld";
            }
        }
        // extra worlds: the key (26.x stores them as dimensions/<ns>/<key>); the panel maps it onto
        // `bukkit:<folder>` for worlds kept in their own folder
        String key = optional(() -> Modern.worldKey(world), null);
        return key != null ? key : "bukkit:" + name;
    }

    static World worldFor(String dimension) {
        if (dimension == null) return Bukkit.getWorlds().get(0);
        if (dimension.startsWith("bukkit:")) return Bukkit.getWorld(dimension.substring(7));
        for (World w : Bukkit.getWorlds()) {
            if (dimension(w).equals(dimension)) return w;
        }
        // the panel names extra worlds minecraft:<folder> (servers without world keys call them bukkit:<name>)
        if (dimension.startsWith("minecraft:")) return Bukkit.getWorld(dimension.substring(10));
        return null;
    }

    private static double[] tps() {
        try {
            Method m = Bukkit.getServer().getClass().getMethod("getTPS");
            return (double[]) m.invoke(Bukkit.getServer());
        } catch (Throwable e) {
            return null;
        }
    }

    private static Double mspt() {
        try {
            Method m = Bukkit.getServer().getClass().getMethod("getAverageTickTime");
            return (Double) m.invoke(Bukkit.getServer());
        } catch (Throwable e) {
            return null;
        }
    }

    private JsonObject serverInfo() {
        JsonObject s = new JsonObject();
        s.addProperty("name", Bukkit.getName());
        s.addProperty("version", Bukkit.getVersion());
        s.addProperty("bukkit_version", Bukkit.getBukkitVersion());
        s.addProperty("minecraft_version", McManagerBukkit.minecraftVersion());
        s.addProperty("max_players", Bukkit.getMaxPlayers());
        s.addProperty("online_players", Bukkit.getOnlinePlayers().size());
        s.addProperty("whitelist", Bukkit.hasWhitelist());
        s.addProperty("online_mode", Bukkit.getOnlineMode());
        s.addProperty("motd", Bukkit.getMotd());
        s.addProperty("plugins", Bukkit.getPluginManager().getPlugins().length);
        s.addProperty("uptime_ms", System.currentTimeMillis() - plugin.startedAt);
        double[] tps = tps();
        if (tps != null) {
            JsonArray a = new JsonArray();
            for (double t : tps) a.add(Math.min(20.0, Math.round(t * 100.0) / 100.0));
            s.add("tps", a);
        }
        Double mspt = mspt();
        if (mspt != null) s.addProperty("mspt", Math.round(mspt * 100.0) / 100.0);
        Runtime rt = Runtime.getRuntime();
        s.addProperty("memory_used", rt.totalMemory() - rt.freeMemory());
        s.addProperty("memory_max", rt.maxMemory());
        return s;
    }

    private JsonObject info() {
        JsonObject o = serverInfo();
        JsonArray worlds = new JsonArray();
        for (World w : Bukkit.getWorlds()) {
            JsonObject j = new JsonObject();
            j.addProperty("name", w.getName());
            j.addProperty("dimension", dimension(w));
            j.addProperty("environment", w.getEnvironment().name().toLowerCase(Locale.ROOT));
            j.addProperty("players", w.getPlayers().size());
            j.addProperty("time", w.getTime());
            j.addProperty("full_time", w.getFullTime());
            j.addProperty("storm", w.hasStorm());
            j.addProperty("thunder", w.isThundering());
            j.addProperty("difficulty", w.getDifficulty().name().toLowerCase(Locale.ROOT));
            // Folia: a world's chunks and entities belong to its regions, not to the thread that answers here
            if (!Sync.FOLIA) {
                j.addProperty("loaded_chunks", w.getLoadedChunks().length);
                j.addProperty("entities", w.getEntities().size());
            }
            Location spawn = w.getSpawnLocation();
            j.add("spawn", pos(spawn));
            try {
                org.bukkit.WorldBorder b = w.getWorldBorder();
                JsonObject border = new JsonObject();
                border.addProperty("center_x", b.getCenter().getX());
                border.addProperty("center_z", b.getCenter().getZ());
                border.addProperty("size", b.getSize());
                border.addProperty("damage_per_block", b.getDamageAmount());
                border.addProperty("safe_zone", b.getDamageBuffer());
                border.addProperty("warning_blocks", b.getWarningDistance());
                border.addProperty("warning_time", b.getWarningTime());
                j.add("border", border);
            } catch (Throwable ignored) {
            }
            worlds.add(j);
        }
        o.add("worlds", worlds);
        return o;
    }

    private static JsonArray pos(Location l) {
        JsonArray a = new JsonArray();
        a.add(l.getX());
        a.add(l.getY());
        a.add(l.getZ());
        return a;
    }

    private static String skin(Player p) {
        String url = optional(() -> Modern.skin(p), null);
        return url != null ? url : optional(() -> legacySkin(p), null);
    }

    /** Before 1.18.1: the textures property of the server's GameProfile (authlib). */
    private static String legacySkin(Player p) throws Exception {
        Object profile = p.getClass().getMethod("getProfile").invoke(p);
        Object properties = profile.getClass().getMethod("getProperties").invoke(profile);
        for (Object property : (Iterable<?>) properties.getClass().getMethod("get", Object.class).invoke(properties, "textures")) {
            String value;
            try {
                value = (String) property.getClass().getMethod("value").invoke(property);
            } catch (NoSuchMethodException e) {
                value = (String) property.getClass().getMethod("getValue").invoke(property);
            }
            JsonObject textures = JsonParser.parseString(new String(java.util.Base64.getDecoder().decode(value), java.nio.charset.StandardCharsets.UTF_8))
                    .getAsJsonObject().getAsJsonObject("textures");
            if (textures != null && textures.has("SKIN")) return textures.getAsJsonObject("SKIN").get("url").getAsString();
        }
        return null;
    }

    /** Player#getPing (Spigot 1.17+), else the server's own field (1.8–1.16). */
    private static int ping(Player p) {
        return optional(() -> (Integer) p.getClass().getMethod("getPing").invoke(p), optional(() -> {
            Object handle = p.getClass().getMethod("getHandle").invoke(p);
            return handle.getClass().getField("ping").getInt(handle);
        }, 0));
    }

    private static String brand(Player p) {
        try {
            Method m = p.getClass().getMethod("getClientBrandName");
            Object v = m.invoke(p);
            return v == null ? null : v.toString();
        } catch (Throwable e) {
            return null;
        }
    }

    private JsonObject summary(Player p) {
        JsonObject o = new JsonObject();
        o.addProperty("uuid", p.getUniqueId().toString());
        o.addProperty("name", p.getName());
        o.addProperty("display_name", p.getDisplayName());
        o.addProperty("world", p.getWorld().getName());
        o.addProperty("dimension", dimension(p.getWorld()));
        Location l = p.getLocation();
        o.add("pos", pos(l));
        o.addProperty("yaw", l.getYaw());
        o.addProperty("pitch", l.getPitch());
        o.addProperty("gamemode", p.getGameMode().name().toLowerCase(Locale.ROOT));
        o.addProperty("health", p.getHealth());
        o.addProperty("max_health", p.getMaxHealth());
        o.addProperty("food", p.getFoodLevel());
        o.addProperty("xp_level", p.getLevel());
        o.addProperty("op", p.isOp());
        o.addProperty("whitelisted", p.isWhitelisted());
        o.addProperty("ping", ping(p));
        o.addProperty("frozen", plugin.state.isFrozen(p.getUniqueId()));
        o.addProperty("muted", plugin.state.isMuted(p.getUniqueId()));
        String skin = skin(p);
        if (skin != null) o.addProperty("skin", skin);
        return o;
    }

    private JsonObject positionSummary(Player p) {
        JsonObject o = new JsonObject();
        o.addProperty("uuid", p.getUniqueId().toString());
        o.addProperty("dimension", dimension(p.getWorld()));
        Location l = p.getLocation();
        o.add("pos", pos(l));
        o.addProperty("yaw", l.getYaw());
        return o;
    }

    private JsonObject players(boolean minimal) {
        JsonObject o = new JsonObject();
        JsonArray list = new JsonArray();
        if (minimal) {
            for (Player p : Bukkit.getOnlinePlayers()) list.add(positionSummary(p));
            o.add("players", list);
            return o;
        }
        for (Player p : Bukkit.getOnlinePlayers()) list.add(summary(p));
        o.add("players", list);
        o.add("server", serverInfo());
        return o;
    }

    // ---------------------------------------------------------------- player

    private JsonObject player(Player p) {
        JsonObject o = summary(p);
        Double absorption = optional(() -> Modern.absorption(p), null);
        if (absorption != null) o.addProperty("absorption", absorption);
        o.addProperty("saturation", p.getSaturation());
        o.addProperty("exhaustion", p.getExhaustion());
        o.addProperty("xp_progress", p.getExp());
        o.addProperty("xp_total", p.getTotalExperience());
        String previous = optional(() -> Modern.previousGameMode(p), null);
        if (previous != null) o.addProperty("previous_gamemode", previous);
        JsonObject abilities = new JsonObject();
        abilities.addProperty("flying", p.isFlying());
        abilities.addProperty("may_fly", p.getAllowFlight());
        abilities.addProperty("instabuild", p.getGameMode() == GameMode.CREATIVE);
        abilities.addProperty("invulnerable", optional(() -> Modern.invulnerable(p), false) || p.getGameMode() == GameMode.CREATIVE || p.getGameMode() == GameMode.SPECTATOR);
        abilities.addProperty("may_build", p.getGameMode() == GameMode.SURVIVAL || p.getGameMode() == GameMode.CREATIVE);
        abilities.addProperty("walk_speed", p.getWalkSpeed() / 2f);
        abilities.addProperty("fly_speed", p.getFlySpeed() / 2f);
        o.add("abilities", abilities);
        o.addProperty("air", p.getRemainingAir());
        o.addProperty("fire", p.getFireTicks());
        o.addProperty("on_ground", p.isOnGround());
        o.addProperty("gliding", optional(() -> Modern.gliding(p), false));
        o.addProperty("selected_slot", p.getInventory().getHeldItemSlot());
        o.addProperty("first_played", p.getFirstPlayed());
        o.addProperty("last_played", System.currentTimeMillis());
        String locale = optional(() -> Modern.locale(p), optional(() -> {
            // 1.8–1.11: Player.Spigot#getLocale
            Object spigot = p.spigot();
            return (String) spigot.getClass().getMethod("getLocale").invoke(spigot);
        }, null));
        if (locale != null) o.addProperty("locale", locale);
        String brand = brand(p);
        if (brand != null) o.addProperty("client_brand", brand);
        InetSocketAddress addr = p.getAddress();
        if (addr != null && addr.getAddress() != null) o.addProperty("ip", addr.getAddress().getHostAddress());

        JsonArray effects = new JsonArray();
        for (PotionEffect e : p.getActivePotionEffects()) {
            JsonObject j = new JsonObject();
            j.addProperty("id", effectId(e.getType()));
            j.addProperty("amplifier", e.getAmplifier());
            j.addProperty("duration", e.getDuration());
            j.addProperty("ambient", e.isAmbient());
            j.addProperty("show_particles", e.hasParticles());
            j.addProperty("show_icon", optional(() -> Modern.effectIcon(e), e.hasParticles()));
            effects.add(j);
        }
        o.add("effects", effects);
        o.add("attributes", attributes(p));

        Location bed = bedSpawn(p);
        o.add("respawn", bed == null ? JsonNull.INSTANCE : location(bed));
        Location death = optional(() -> Modern.lastDeath(p), null);
        o.add("last_death", death == null ? JsonNull.INSTANCE : location(death));

        PlayerInventory inv = p.getInventory();
        JsonArray items = new JsonArray();
        ItemStack[] storage = optional(() -> Modern.storage(p), inv.getContents());
        for (int i = 0; i < storage.length && i < 36; i++) {
            JsonObject j = Items.toJson(storage[i], i);
            if (j != null) items.add(j);
        }
        o.add("inventory", items);
        JsonObject eq = new JsonObject();
        put(eq, "head", inv.getHelmet());
        put(eq, "chest", inv.getChestplate());
        put(eq, "legs", inv.getLeggings());
        put(eq, "feet", inv.getBoots());
        put(eq, "offhand", optional(() -> Modern.offhand(p), null));
        o.add("equipment", eq);
        JsonArray ender = new JsonArray();
        ItemStack[] ec = p.getEnderChest().getContents();
        for (int i = 0; i < ec.length; i++) {
            JsonObject j = Items.toJson(ec[i], i);
            if (j != null) ender.add(j);
        }
        o.add("ender_chest", ender);
        Integer recipes = optional(() -> Modern.recipeCount(p), null);
        if (recipes != null) o.addProperty("recipe_count", recipes);
        return o;
    }

    /** The panel polls a watched player every second; the respawn point changes a lot less often. */
    @SuppressWarnings("deprecation")
    private Location bedSpawn(Player p) {
        long now = System.currentTimeMillis();
        Object[] cached = bedSpawns.get(p.getUniqueId());
        if (cached != null && now - (Long) cached[0] < BED_SPAWN_MS) return (Location) cached[1];
        Location bed = null;
        try {
            bed = p.getBedSpawnLocation();
        } catch (Throwable ignored) {
        }
        bedSpawns.put(p.getUniqueId(), new Object[] {now, bed});
        return bed;
    }

    private static void put(JsonObject o, String key, ItemStack item) {
        JsonObject j = Items.toJson(item, null);
        if (j != null) o.add(key, j);
    }

    private static JsonObject location(Location l) {
        JsonObject o = new JsonObject();
        o.addProperty("dimension", l.getWorld() != null ? dimension(l.getWorld()) : "minecraft:overworld");
        o.addProperty("x", l.getX());
        o.addProperty("y", l.getY());
        o.addProperty("z", l.getZ());
        o.addProperty("yaw", l.getYaw());
        return o;
    }

    private static JsonArray attributes(Player p) {
        JsonArray out = new JsonArray();
        if (!Version.atLeast(1, 9)) return out;
        try {
            for (Modern.AttributeValue a : Modern.attributes(p)) {
                JsonObject j = new JsonObject();
                j.addProperty("id", a.id);
                j.addProperty("base", a.base);
                j.addProperty("value", a.value);
                JsonArray mods = new JsonArray();
                for (String[] m : a.modifiers) {
                    JsonObject mj = new JsonObject();
                    mj.addProperty("id", m[0]);
                    mj.addProperty("amount", Double.parseDouble(m[1]));
                    mj.addProperty("operation", m[2]);
                    mods.add(mj);
                }
                j.add("modifiers", mods);
                out.add(j);
            }
        } catch (Throwable ignored) {
            // attribute API differs between versions; the panel shows saved values instead
        }
        return out;
    }

    /** "minecraft:strength", from the key (1.18+) or Bukkit's old name. */
    @SuppressWarnings("deprecation")
    static String effectId(PotionEffectType type) {
        String key = optional(() -> Modern.key(type), null);
        return key != null ? key : Legacy.effectId(type.getName());
    }

    // ---------------------------------------------------------------- edits

    private JsonElement update(Player p, JsonObject patch) {
        if (patch == null) return new JsonObject();
        if (has(patch, "gamemode")) p.setGameMode(GameMode.valueOf(patch.get("gamemode").getAsString().toUpperCase(Locale.ROOT)));
        if (has(patch, "health")) p.setHealth(Math.max(0, Math.min(p.getMaxHealth(), patch.get("health").getAsDouble())));
        if (has(patch, "food")) p.setFoodLevel(patch.get("food").getAsInt());
        if (has(patch, "saturation")) p.setSaturation(patch.get("saturation").getAsFloat());
        if (has(patch, "xp_level")) p.setLevel(patch.get("xp_level").getAsInt());
        if (has(patch, "xp_progress")) p.setExp(Math.max(0f, Math.min(0.9999f, patch.get("xp_progress").getAsFloat())));
        if (has(patch, "absorption")) {
            double v = patch.get("absorption").getAsDouble();
            optional(() -> {
                Modern.setAbsorption(p, v);
                return null;
            }, null);
        }
        if (has(patch, "fire")) p.setFireTicks(patch.get("fire").getAsInt());
        if (has(patch, "air")) p.setRemainingAir(patch.get("air").getAsInt());
        if (has(patch, "may_fly")) p.setAllowFlight(patch.get("may_fly").getAsBoolean());
        if (has(patch, "flying")) {
            boolean fly = patch.get("flying").getAsBoolean();
            if (fly) p.setAllowFlight(true);
            p.setFlying(fly);
        }
        if (has(patch, "invulnerable")) {
            boolean v = patch.get("invulnerable").getAsBoolean();
            optional(() -> {
                Modern.setInvulnerable(p, v);
                return null;
            }, null);
        }
        if (has(patch, "walk_speed")) p.setWalkSpeed(Math.max(-1f, Math.min(1f, patch.get("walk_speed").getAsFloat() * 2f)));
        if (has(patch, "fly_speed")) p.setFlySpeed(Math.max(-1f, Math.min(1f, patch.get("fly_speed").getAsFloat() * 2f)));
        if (has(patch, "selected_slot")) p.getInventory().setHeldItemSlot(patch.get("selected_slot").getAsInt());
        if (has(patch, "effects")) {
            for (PotionEffect e : p.getActivePotionEffects()) p.removePotionEffect(e.getType());
            for (JsonElement el : patch.getAsJsonArray("effects")) {
                JsonObject e = el.getAsJsonObject();
                PotionEffectType type = effect(e.get("id").getAsString());
                int duration = e.has("duration") ? e.get("duration").getAsInt() : 600;
                int amplifier = e.has("amplifier") ? e.get("amplifier").getAsInt() : 0;
                boolean ambient = e.has("ambient") && e.get("ambient").getAsBoolean();
                boolean particles = !e.has("show_particles") || e.get("show_particles").getAsBoolean();
                boolean icon = !e.has("show_icon") || e.get("show_icon").getAsBoolean();
                PotionEffect effect = Version.atLeast(1, 14)
                        ? optional(() -> Modern.effect(type, duration, amplifier, ambient, particles, icon), null)
                        : null;
                p.addPotionEffect(effect != null ? effect : new PotionEffect(type, duration, amplifier, ambient, particles));
            }
        }
        if (has(patch, "location")) {
            JsonObject l = patch.getAsJsonObject("location");
            World w = worldFor(l.has("dimension") ? l.get("dimension").getAsString() : null);
            if (w == null) throw new IllegalArgumentException("unknown world/dimension");
            Location target = new Location(w, l.get("x").getAsDouble(), l.get("y").getAsDouble(), l.get("z").getAsDouble(),
                    has(l, "yaw") ? l.get("yaw").getAsFloat() : p.getLocation().getYaw(), p.getLocation().getPitch());
            teleport(p, target);
        }
        return new JsonObject();
    }

    private static boolean has(JsonObject o, String key) {
        return o.has(key) && !o.get(key).isJsonNull();
    }

    @SuppressWarnings("deprecation")
    static PotionEffectType effect(String id) {
        PotionEffectType type = optional(() -> Modern.effectByKey(id), null);
        if (type == null) type = PotionEffectType.getByName(Legacy.effectName(id));
        if (type == null) throw new IllegalArgumentException("unknown effect " + id);
        return type;
    }

    /** A teleport the panel asked for: it also moves a frozen player (see {@link Events}). */
    private void teleport(Player p, Location target) {
        UUID id = p.getUniqueId();
        if (Sync.FOLIA) {
            // happens later, on the target's region
            plugin.ownTeleports.put(id, System.currentTimeMillis() + 5000);
            Modern.teleportAsync(p, target);
            return;
        }
        plugin.ownTeleports.put(id, System.currentTimeMillis() + 5000);
        try {
            p.teleport(target);
        } finally {
            plugin.ownTeleports.remove(id);
        }
    }

    private static void requireOffhand() {
        if (!Version.atLeast(1, 9)) throw BridgeError.unsupported("there is no off-hand before 1.9");
    }

    private void setSlot(Player p, String slot, ItemStack item) {
        PlayerInventory inv = p.getInventory();
        String[] parts = slot.split(":", 2);
        switch (parts[0]) {
            case "inv":
                inv.setItem(Integer.parseInt(parts[1]), item);
                return;
            case "ender":
                p.getEnderChest().setItem(Integer.parseInt(parts[1]), item);
                return;
            case "offhand":
                requireOffhand();
                Modern.setOffhand(p, item);
                return;
            case "armor":
                switch (parts[1]) {
                    case "head":
                        inv.setHelmet(item);
                        return;
                    case "chest":
                        inv.setChestplate(item);
                        return;
                    case "legs":
                        inv.setLeggings(item);
                        return;
                    case "feet":
                        inv.setBoots(item);
                        return;
                    default:
                        throw new IllegalArgumentException("bad slot " + slot);
                }
            default:
                throw new IllegalArgumentException("bad slot " + slot);
        }
    }

    private ItemStack getSlot(Player p, String slot) {
        PlayerInventory inv = p.getInventory();
        String[] parts = slot.split(":", 2);
        switch (parts[0]) {
            case "inv":
                return inv.getItem(Integer.parseInt(parts[1]));
            case "ender":
                return p.getEnderChest().getItem(Integer.parseInt(parts[1]));
            case "offhand":
                requireOffhand();
                return Modern.offhand(p);
            case "armor":
                switch (parts[1]) {
                    case "head":
                        return inv.getHelmet();
                    case "chest":
                        return inv.getChestplate();
                    case "legs":
                        return inv.getLeggings();
                    case "feet":
                        return inv.getBoots();
                    default:
                        throw new IllegalArgumentException("bad slot " + slot);
                }
            default:
                throw new IllegalArgumentException("bad slot " + slot);
        }
    }

    private JsonElement inventory(Player p, JsonArray ops) {
        for (JsonElement el : ops) {
            JsonObject op = el.getAsJsonObject();
            switch (op.get("op").getAsString()) {
                case "set":
                    setSlot(p, op.get("slot").getAsString(), Items.fromJson(op.get("item")));
                    break;
                case "move": {
                    String from = op.get("from").getAsString(), to = op.get("to").getAsString();
                    ItemStack a = getSlot(p, from), b = getSlot(p, to);
                    a = a == null ? null : a.clone();
                    b = b == null ? null : b.clone();
                    setSlot(p, to, a);
                    setSlot(p, from, b);
                    break;
                }
                case "clear": {
                    String target = op.get("target").getAsString();
                    PlayerInventory inv = p.getInventory();
                    if (target.equals("inventory") || target.equals("all")) {
                        for (int i = 0; i < 36; i++) inv.setItem(i, null);
                    }
                    if (target.equals("armor") || target.equals("all")) {
                        inv.setArmorContents(new ItemStack[4]);
                        if (Version.atLeast(1, 9)) Modern.setOffhand(p, null);
                    }
                    if (target.equals("ender") || target.equals("all")) p.getEnderChest().clear();
                    break;
                }
                default:
                    throw BridgeError.unsupported("unknown inventory op");
            }
        }
        p.updateInventory();
        return new JsonObject();
    }

    /**
     * Re-reads an online player's data from their file (after the panel edited it), so changes the
     * plugin has no direct handler for still apply immediately.
     */
    private JsonElement load(Player p) {
        p.loadData();
        p.updateInventory();
        return new JsonObject();
    }

    private JsonElement save(JsonObject req) throws Exception {
        UUID uuid = UUID.fromString(req.get("uuid").getAsString());
        Player p = Bukkit.getPlayer(uuid);
        if (p == null) return new JsonObject();
        boolean force = req.has("force") && req.get("force").getAsBoolean();
        // reads save a player at most every 2 s; edits (force) always save
        long now = System.currentTimeMillis();
        Long last = lastSave.get(uuid);
        if (!force && last != null && now - last < 2000) return new JsonObject();
        lastSave.put(uuid, now);
        Sync.entity(plugin, p, () -> {
            p.saveData();
            saveStatsAndAdvancements(p);
            return null;
        });
        return new JsonObject();
    }

    /** Statistics and advancements live outside the player file; Paper exposes the vanilla savers by their Mojang names. */
    private static void saveStatsAndAdvancements(Player p) {
        try {
            Object handle = p.getClass().getMethod("getHandle").invoke(p);
            for (String getter : new String[] {"getStats", "getAdvancements"}) {
                try {
                    Object o = handle.getClass().getMethod(getter).invoke(handle);
                    o.getClass().getMethod("save").invoke(o);
                } catch (Throwable ignored) {
                    // not available (obfuscated Spigot); the server's autosave covers it
                }
            }
        } catch (Throwable ignored) {
        }
    }

    // ---------------------------------------------------------------- chat

    /** A panel user talking in chat: "[Panel] <name> message", shown to everyone and logged to the console. */
    private JsonElement chatSend(JsonObject req) throws Exception {
        String name = req.get("name").getAsString();
        String message = req.get("message").getAsString();
        if (message.trim().isEmpty() || message.length() > 256 || name.length() > 64) throw new IllegalArgumentException("invalid message");
        // the first element of a JSON text array is the parent of the others: keep it empty so the
        // tag's aqua doesn't spill into the message, which defaults to white
        JsonArray text = new JsonArray();
        text.add("");
        JsonObject tag = new JsonObject();
        tag.addProperty("text", "[Panel] ");
        tag.addProperty("color", "aqua");
        text.add(tag);
        JsonObject who = new JsonObject();
        who.addProperty("text", "<" + name + "> ");
        who.addProperty("color", "white");
        text.add(who);
        // formatted by the panel (& codes / MiniMessage, already reduced to styled text), else plain
        JsonObject body;
        if (req.has("component") && req.get("component").isJsonObject()) {
            body = req.get("component").getAsJsonObject().deepCopy();
        } else {
            body = new JsonObject();
            body.addProperty("text", message);
        }
        if (!body.has("color")) body.addProperty("color", "white");
        text.add(body);
        BaseComponent[] line = Control.components(text);
        Sync.global(plugin, () -> {
            for (Player p : Bukkit.getOnlinePlayers()) p.spigot().sendMessage(line);
            return null;
        });
        plugin.getLogger().info("[Panel] <" + name + "> " + message);
        plugin.chat.add("panel", null, name, message, req.has("component") && req.get("component").isJsonObject() ? req.get("component") : null);
        return new JsonObject();
    }

    /** A panel user writing to one player; the player answers with /panelreply. */
    private JsonElement chatPrivate(JsonObject req) throws Exception {
        UUID uuid = UUID.fromString(req.get("uuid").getAsString());
        String name = req.get("name").getAsString();
        String message = req.get("message").getAsString();
        if (message.trim().isEmpty() || message.length() > 256 || name.length() > 64) throw new IllegalArgumentException("invalid message");
        JsonElement component = req.has("component") && req.get("component").isJsonObject() ? req.get("component") : null;
        Player p = Bukkit.getPlayer(uuid);
        if (p == null || !p.isOnline()) throw new IllegalStateException("player is not online");
        Sync.entity(plugin, p, () -> {
            p.spigot().sendMessage(PrivateChat.toPlayer(name, message, component));
            return null;
        });
        plugin.getLogger().info("[Panel] " + name + " -> " + p.getName() + ": " + message);
        if (plugin.privateChat != null) plugin.privateChat.contacted(uuid);
        plugin.chat.add("private_out", null, name, message, component, uuid, p.getName());
        return new JsonObject();
    }

    /** Every game rule of one world with its current value (names as the server knows them). */
    @SuppressWarnings("deprecation")
    private JsonElement gameRules(JsonObject req) throws Exception {
        World w = worldFor(req.has("dimension") ? req.get("dimension").getAsString() : null);
        if (w == null) throw new IllegalArgumentException("unknown world");
        return Sync.global(plugin, () -> {
            JsonObject rules = new JsonObject();
            for (String name : w.getGameRules()) {
                String value = w.getGameRuleValue(name);
                if (value != null) rules.addProperty(name, value);
            }
            JsonObject r = new JsonObject();
            r.addProperty("world", w.getName());
            r.add("rules", rules);
            return r;
        });
    }

    // ---------------------------------------------------------------- registries

    /** Every enchantment the server knows (vanilla, datapacks and plugins), with its name where the API has it. */
    @SuppressWarnings("deprecation")
    private JsonElement enchantments() {
        JsonArray out = new JsonArray();
        if (Version.atLeast(1, 13)) {
            for (Modern.EnchantmentInfo e : Modern.enchantments()) {
                JsonObject o = new JsonObject();
                o.addProperty("id", e.id);
                o.addProperty("max_level", e.maxLevel);
                if (e.nameJson != null) {
                    try {
                        o.add("name", JsonParser.parseString(e.nameJson));
                    } catch (Throwable ignored) {
                    }
                }
                out.add(o);
            }
        } else {
            for (org.bukkit.enchantments.Enchantment e : org.bukkit.enchantments.Enchantment.values()) {
                JsonObject o = new JsonObject();
                o.addProperty("id", Legacy.enchantmentId(e.getName()));
                o.addProperty("max_level", e.getMaxLevel());
                out.add(o);
            }
        }
        JsonObject r = new JsonObject();
        r.add("enchantments", out);
        return r;
    }

    // ---------------------------------------------------------------- world

    /** Highest block at x/z (for teleports without a y); null when the chunk was never generated. */
    private JsonElement surface(JsonObject req) throws Exception {
        World w = worldFor(req.has("dimension") ? req.get("dimension").getAsString() : null);
        if (w == null) throw new IllegalArgumentException("unknown dimension");
        int x = req.get("x").getAsInt(), z = req.get("z").getAsInt();
        return Sync.region(plugin, w, x >> 4, z >> 4, () -> {
            JsonObject r = new JsonObject();
            boolean generated = Version.atLeast(1, 13, 1) ? Modern.chunkGenerated(w, x >> 4, z >> 4) : w.loadChunk(x >> 4, z >> 4, false);
            if (!generated) {
                r.add("y", JsonNull.INSTANCE);
                return r;
            }
            int y;
            if (w.getEnvironment() == World.Environment.NETHER) {
                // below the bedrock roof: the highest spot with two free blocks above solid ground
                y = Integer.MIN_VALUE;
                int min = Version.atLeast(1, 17) ? Modern.minHeight(w) : 0;
                for (int i = 120; i > min; i--) {
                    if (w.getBlockAt(x, i, z).isEmpty() && w.getBlockAt(x, i + 1, z).isEmpty()
                            && w.getBlockAt(x, i - 1, z).getType().isSolid()) {
                        y = i;
                        break;
                    }
                }
                if (y == Integer.MIN_VALUE) y = 64;
            } else {
                y = w.getHighestBlockYAt(x, z) + 1;
            }
            r.addProperty("y", y);
            return r;
        });
    }

    private final java.util.concurrent.atomic.AtomicInteger pregenDone = new java.util.concurrent.atomic.AtomicInteger();
    private volatile int pregenTotal;
    private volatile boolean pregenRunning;
    private volatile String pregenError;

    private JsonObject pregenStatus() {
        JsonObject r = new JsonObject();
        r.addProperty("running", pregenRunning);
        r.addProperty("done", pregenDone.get());
        r.addProperty("total", pregenTotal);
        if (pregenError != null) r.addProperty("error", pregenError);
        return r;
    }

    /**
     * Generates the chunks within `radius` around the world spawn (the panel asks for the view
     * distance on fresh worlds, so the map has something to show), then saves the world.
     */
    private JsonElement pregenerate(JsonObject req) throws Exception {
        if (pregenRunning) return pregenStatus();
        World w = worldFor(req.has("dimension") ? req.get("dimension").getAsString() : null);
        if (w == null) throw new IllegalArgumentException("unknown dimension");
        int radius = Math.max(1, Math.min(32, req.get("radius").getAsInt()));
        Location spawn = Sync.global(plugin, w::getSpawnLocation);
        int cx = spawn.getBlockX() >> 4, cz = spawn.getBlockZ() >> 4;
        java.util.ArrayDeque<int[]> queue = new java.util.ArrayDeque<>();
        for (int r = 0; r <= radius; r++) {
            // spiral-ish order: rings from the centre outwards
            for (int x = -r; x <= r; x++) {
                for (int z = -r; z <= r; z++) {
                    if (Math.max(Math.abs(x), Math.abs(z)) == r) queue.add(new int[] {cx + x, cz + z});
                }
            }
        }
        pregenTotal = queue.size();
        pregenDone.set(0);
        pregenError = null;
        pregenRunning = true;
        boolean started = false;
        try {
            if (hasAsyncChunks(w)) {
                for (int i = 0; i < 8; i++) nextAsyncChunk(w, queue);
            } else {
                // Spigot: a few chunks per tick on the main thread
                new BukkitRunnable() {
                    @Override
                    public void run() {
                        try {
                            for (int i = 0; i < 4 && !queue.isEmpty(); i++) {
                                int[] c = queue.poll();
                                w.loadChunk(c[0], c[1], true);
                                pregenDone.incrementAndGet();
                            }
                        } catch (Throwable e) {
                            cancel();
                            abortPregen(queue, e);
                            return;
                        }
                        if (queue.isEmpty()) {
                            cancel();
                            finishPregen(w);
                        }
                    }
                }.runTaskTimer(plugin, 1L, 1L);
            }
            started = true;
        } finally {
            // nothing was scheduled: without this every later request would only see "running"
            if (!started) pregenRunning = false;
        }
        return pregenStatus();
    }

    /** Stops a run that can't go on (the world was unloaded, the server is stopping). */
    private void abortPregen(java.util.ArrayDeque<int[]> queue, Throwable e) {
        synchronized (queue) {
            queue.clear();
        }
        if (pregenError == null) pregenError = String.valueOf(e.getMessage() != null ? e.getMessage() : e);
        pregenRunning = false;
    }

    private static boolean hasAsyncChunks(World w) {
        try {
            w.getClass().getMethod("getChunkAtAsync", int.class, int.class, boolean.class);
            return true;
        } catch (Throwable e) {
            return false;
        }
    }

    private void nextAsyncChunk(World w, java.util.ArrayDeque<int[]> queue) {
        int[] c;
        synchronized (queue) {
            c = queue.poll();
        }
        if (c == null) {
            if (pregenDone.get() >= pregenTotal && pregenRunning) finishPregen(w);
            return;
        }
        try {
            Modern.chunkAsync(w, c[0], c[1]).whenComplete((chunk, err) -> {
                if (err != null && pregenError == null) pregenError = String.valueOf(err.getMessage());
                pregenDone.incrementAndGet();
                nextAsyncChunk(w, queue);
            });
        } catch (Throwable e) {
            abortPregen(queue, e);
        }
    }

    private synchronized void finishPregen(World w) {
        if (!pregenRunning) return;
        try {
            // write the new chunks to the region files right away (Folia saves on its own schedule)
            if (!Sync.FOLIA) Sync.global(plugin, () -> {
                w.save();
                return null;
            });
            plugin.getLogger().info("Pre-generated " + pregenTotal + " chunks around the spawn of " + w.getName() + " for the panel map.");
        } catch (Throwable e) {
            plugin.getLogger().fine("could not save after pre-generating: " + e);
        } finally {
            pregenRunning = false;
        }
    }

    // ---------------------------------------------------------------- actions

    @SuppressWarnings("deprecation")
    private JsonElement action(JsonObject req) throws Exception {
        UUID uuid = UUID.fromString(req.get("uuid").getAsString());
        JsonObject a = req.getAsJsonObject("action");
        String action = a.get("action").getAsString();
        String reason = has(a, "reason") ? a.get("reason").getAsString() : null;
        Player online = Bukkit.getPlayer(uuid);
        OfflinePlayer offline = Bukkit.getOfflinePlayer(uuid);
        String name = offline.getName() != null ? offline.getName() : (has(req, "name") ? req.get("name").getAsString() : null);

        switch (action) {
            case "ban": {
                Date expires = has(a, "duration_minutes") ? new Date(System.currentTimeMillis() + a.get("duration_minutes").getAsLong() * 60_000L) : null;
                final String n = name;
                return Sync.global(plugin, () -> {
                    ban(uuid, n, reason == null ? "Banned by an operator." : reason, expires);
                    Player p = Bukkit.getPlayer(uuid);
                    if (p != null) kick(p, reason == null ? "You are banned from this server." : reason);
                    return new JsonObject();
                });
            }
            case "unban": {
                final String n = name;
                return Sync.global(plugin, () -> {
                    unban(uuid, n);
                    return new JsonObject();
                });
            }
            case "op":
            case "deop":
            case "whitelist_add":
            case "whitelist_remove": {
                final String n = name;
                return Sync.global(plugin, () -> {
                    Control.permission(offline, action, n);
                    return new JsonObject();
                });
            }
            case "freeze":
                plugin.state.setFrozen(uuid, a.get("enabled").getAsBoolean());
                return new JsonObject();
            case "mute": {
                boolean enabled = a.get("enabled").getAsBoolean();
                long until = enabled && has(a, "minutes") ? System.currentTimeMillis() + a.get("minutes").getAsLong() * 60_000L : (enabled ? Long.MAX_VALUE : 0);
                plugin.state.setMuted(uuid, until);
                return new JsonObject();
            }
            default:
                break;
        }

        if (online == null) throw new IllegalStateException("player is not online");
        return Sync.entity(plugin, online, () -> {
            switch (action) {
                case "kick":
                    kick(online, reason == null ? "Kicked by an operator." : reason);
                    break;
                case "ban_ip": {
                    InetSocketAddress addr = online.getAddress();
                    if (addr == null) throw new IllegalStateException("player has no address");
                    String ip = addr.getAddress().getHostAddress();
                    Sync.global(plugin, () -> {
                        if (Bukkit.getBanList(BanList.Type.IP).addBan(ip, reason == null ? "Banned by an operator." : reason, null, "Panel") == null) {
                            throw new IllegalStateException("the server did not create the ban");
                        }
                        return null;
                    });
                    kick(online, reason == null ? "You are banned from this server." : reason);
                    break;
                }
                case "message":
                    Control.message(online, a.get("message"));
                    break;
                case "action_bar":
                    Control.actionBar(online, a.get("message"));
                    break;
                case "title":
                    Control.title(online, a.get("title"), has(a, "subtitle") ? a.get("subtitle") : null,
                            has(a, "fade_in") ? a.get("fade_in").getAsInt() : 10,
                            has(a, "stay") ? a.get("stay").getAsInt() : 70,
                            has(a, "fade_out") ? a.get("fade_out").getAsInt() : 20);
                    break;
                case "kill":
                    online.setHealth(0);
                    break;
                case "heal":
                    online.setHealth(online.getMaxHealth());
                    online.setFireTicks(0);
                    break;
                case "feed":
                    online.setFoodLevel(20);
                    online.setSaturation(20f);
                    break;
                case "clear_effects":
                    for (PotionEffect e : online.getActivePotionEffects()) online.removePotionEffect(e.getType());
                    break;
                case "strike":
                    online.getWorld().strikeLightning(online.getLocation());
                    break;
                case "teleport_to_spawn": {
                    Location bed = online.getBedSpawnLocation();
                    teleport(online, bed != null ? bed : Bukkit.getWorlds().get(0).getSpawnLocation());
                    break;
                }
                case "teleport_to_player": {
                    String target = a.get("target").getAsString();
                    Player t;
                    try {
                        t = Bukkit.getPlayer(UUID.fromString(target));
                    } catch (IllegalArgumentException e) {
                        t = Bukkit.getPlayerExact(target);
                    }
                    if (t == null) throw new IllegalArgumentException("target player is not online");
                    teleport(online, t.getLocation());
                    break;
                }
                default:
                    throw BridgeError.unsupported("unsupported action " + action);
            }
            return new JsonObject();
        });
    }

    /**
     * Bans by the profile's uuid where the API has profile bans (1.20.1+), by name before. Says so
     * when the server made no ban (a name it can't resolve), instead of reporting success.
     */
    @SuppressWarnings("deprecation")
    private static void ban(UUID uuid, String name, String reason, Date expires) {
        if (Version.atLeast(1, 20, 1)) {
            try {
                if (!Modern.banProfile(uuid, name, reason, expires, "Panel")) throw new IllegalStateException("the server did not create the ban");
                return;
            } catch (LinkageError e) {
                // a server without the profile ban list after all: by name
            }
        }
        if (name == null) throw new IllegalArgumentException("player has no known name");
        if (Bukkit.getBanList(BanList.Type.NAME).addBan(name, reason, expires, "Panel") == null) {
            throw new IllegalStateException("the server did not create the ban (it doesn't know a player named " + name + ")");
        }
    }

    @SuppressWarnings("deprecation")
    private static void unban(UUID uuid, String name) {
        if (Version.atLeast(1, 20, 1)) {
            try {
                Modern.pardonProfile(uuid, name);
                return;
            } catch (LinkageError e) {
                // by name
            }
        }
        if (name == null) throw new IllegalArgumentException("player has no known name");
        Bukkit.getBanList(BanList.Type.NAME).pardon(name);
    }

    @SuppressWarnings("deprecation")
    private static void kick(Player p, String reason) {
        p.kickPlayer(reason);
    }

    static List<String> names(List<Player> players) {
        List<String> out = new ArrayList<>();
        for (Player p : players) out.add(p.getName());
        return out;
    }
}
