package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import dev.xcrafttm.mcmanager.bukkit.modern.Modern;
import dev.xcrafttm.mcmanager.common.BridgeError;
import dev.xcrafttm.mcmanager.common.Json;
import net.md_5.bungee.api.chat.BaseComponent;
import net.md_5.bungee.api.chat.TextComponent;
import net.md_5.bungee.chat.ComponentSerializer;
import org.bukkit.Bukkit;
import org.bukkit.Difficulty;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.OfflinePlayer;
import org.bukkit.World;
import org.bukkit.WorldBorder;
import org.bukkit.entity.Player;

import java.lang.reflect.Method;
import java.util.Locale;
import java.util.Map;

/**
 * Server, world and player changes through the Bukkit API (instead of console commands). Methods
 * newer than 1.8.8 are looked up by reflection, so a missing one only means "applies after a
 * restart" (or, for the few things without any API, a vanilla command).
 */
final class Control {
    private final McManagerBukkit plugin;

    Control(McManagerBukkit plugin) {
        this.plugin = plugin;
    }

    /** Calls {@code target.name(args)} if the server has that method; false otherwise. */
    static boolean call(Object target, String name, Class<?>[] types, Object... args) {
        try {
            Method m = target.getClass().getMethod(name, types);
            m.invoke(target, args);
            return true;
        } catch (NoSuchMethodException e) {
            return false;
        } catch (ReflectiveOperationException e) {
            Throwable cause = e.getCause() != null ? e.getCause() : e;
            throw new IllegalStateException(name + ": " + cause.getMessage(), cause);
        }
    }

    private static boolean bool(String v) {
        return v.equalsIgnoreCase("true");
    }

    // ---------------------------------------------------------------- server.properties, live

    /**
     * Applies server.properties values to the running server where the API allows it. The panel
     * writes the file either way; the reply lists what is live already.
     */
    JsonElement serverSettings(JsonObject req) throws Exception {
        JsonObject props = req.getAsJsonObject("properties");
        return Sync.global(plugin, () -> {
            JsonArray live = new JsonArray();
            for (Map.Entry<String, JsonElement> e : props.entrySet()) {
                if (applyProperty(e.getKey(), e.getValue().getAsString())) live.add(e.getKey());
            }
            JsonObject r = new JsonObject();
            r.add("live", live);
            return r;
        });
    }

    private static boolean applyProperty(String key, String value) {
        switch (key) {
            case "difficulty": {
                Difficulty d = Difficulty.valueOf(value.toUpperCase(Locale.ROOT));
                for (World w : Bukkit.getWorlds()) w.setDifficulty(d);
                return true;
            }
            case "gamemode":
                Bukkit.setDefaultGameMode(GameMode.valueOf(value.toUpperCase(Locale.ROOT)));
                return true;
            case "white-list":
                Bukkit.setWhitelist(bool(value));
                return true;
            case "enforce-whitelist":
                return call(Bukkit.getServer(), "setWhitelistEnforced", new Class<?>[] {boolean.class}, bool(value));
            case "pvp":
                for (World w : Bukkit.getWorlds()) w.setPVP(bool(value));
                return true;
            case "spawn-protection":
                Bukkit.setSpawnRadius(Integer.parseInt(value));
                return true;
            case "spawn-monsters":
            case "spawn-animals":
                for (World w : Bukkit.getWorlds()) {
                    boolean monsters = key.equals("spawn-monsters") ? bool(value) : w.getAllowMonsters();
                    boolean animals = key.equals("spawn-animals") ? bool(value) : w.getAllowAnimals();
                    w.setSpawnFlags(monsters, animals);
                }
                return true;
            case "player-idle-timeout":
                Bukkit.setIdleTimeout(Integer.parseInt(value));
                return true;
            case "max-players":
                return call(Bukkit.getServer(), "setMaxPlayers", new Class<?>[] {int.class}, Integer.parseInt(value));
            case "motd":
                return call(Bukkit.getServer(), "setMotd", new Class<?>[] {String.class}, value);
            case "hardcore": {
                boolean any = false;
                for (World w : Bukkit.getWorlds()) any |= call(w, "setHardcore", new Class<?>[] {boolean.class}, bool(value));
                return any;
            }
            case "view-distance": {
                boolean any = false;
                for (World w : Bukkit.getWorlds()) any |= call(w, "setViewDistance", new Class<?>[] {int.class}, Integer.parseInt(value));
                return any;
            }
            case "simulation-distance": {
                boolean any = false;
                for (World w : Bukkit.getWorlds()) any |= call(w, "setSimulationDistance", new Class<?>[] {int.class}, Integer.parseInt(value));
                return any;
            }
            default:
                // online-mode, allow-flight, allow-nether, force-gamemode, ...: read at startup only
                return false;
        }
    }

    // ---------------------------------------------------------------- worlds

    /** Time, weather, spawn and world border of one world (the main one by default). */
    JsonElement worldSettings(JsonObject req) throws Exception {
        World w = BukkitHandler.worldFor(req.has("dimension") && !req.get("dimension").isJsonNull() ? req.get("dimension").getAsString() : null);
        if (w == null) throw new IllegalArgumentException("unknown world");
        JsonObject a = req.getAsJsonObject("action");
        String action = a.get("action").getAsString();
        return Sync.global(plugin, () -> {
            switch (action) {
                case "time":
                    w.setTime(time(a.get("value").getAsString()));
                    break;
                case "weather": {
                    String v = a.get("value").getAsString();
                    // like /weather: a random 5–15 minutes
                    int ticks = (300 + (int) (Math.random() * 600)) * 20;
                    w.setStorm(!v.equals("clear"));
                    w.setThundering(v.equals("thunder"));
                    w.setWeatherDuration(ticks);
                    if (v.equals("thunder")) w.setThunderDuration(ticks);
                    break;
                }
                case "spawn":
                    w.setSpawnLocation(a.get("x").getAsInt(), a.get("y").getAsInt(), a.get("z").getAsInt());
                    break;
                case "border": {
                    WorldBorder b = w.getWorldBorder();
                    if (has(a, "center_x") || has(a, "center_z")) {
                        Location c = b.getCenter();
                        b.setCenter(has(a, "center_x") ? a.get("center_x").getAsDouble() : c.getX(), has(a, "center_z") ? a.get("center_z").getAsDouble() : c.getZ());
                    }
                    if (has(a, "size")) {
                        long seconds = has(a, "seconds") ? a.get("seconds").getAsLong() : 0;
                        if (seconds > 0) b.setSize(a.get("size").getAsDouble(), seconds);
                        else b.setSize(a.get("size").getAsDouble());
                    }
                    if (has(a, "damage_per_block")) b.setDamageAmount(a.get("damage_per_block").getAsDouble());
                    if (has(a, "safe_zone")) b.setDamageBuffer(a.get("safe_zone").getAsDouble());
                    if (has(a, "warning_blocks")) b.setWarningDistance(a.get("warning_blocks").getAsInt());
                    if (has(a, "warning_time")) b.setWarningTime(a.get("warning_time").getAsInt());
                    break;
                }
                default:
                    throw BridgeError.unsupported("unknown world action " + action);
            }
            return new JsonObject();
        });
    }

    private static boolean has(JsonObject o, String key) {
        return o.has(key) && !o.get(key).isJsonNull();
    }

    private static long time(String v) {
        switch (v) {
            case "day":
                return 1000;
            case "noon":
                return 6000;
            case "night":
                return 13000;
            case "midnight":
                return 18000;
            default:
                return Long.parseLong(v);
        }
    }

    /** Sets game rules of one world: typed through the GameRule API (1.13+), else by name. */
    @SuppressWarnings("deprecation")
    JsonElement setGameRules(JsonObject req) throws Exception {
        World w = BukkitHandler.worldFor(req.has("dimension") && !req.get("dimension").isJsonNull() ? req.get("dimension").getAsString() : null);
        if (w == null) throw new IllegalArgumentException("unknown world");
        JsonObject rules = req.getAsJsonObject("rules");
        return Sync.global(plugin, () -> {
            JsonArray applied = new JsonArray();
            for (Map.Entry<String, JsonElement> e : rules.entrySet()) {
                String name = e.getKey(), value = e.getValue().getAsString();
                // the server's own spelling: with or without the namespace
                String bare = name.startsWith("minecraft:") ? name.substring(10) : name;
                boolean ok = false;
                for (String candidate : new String[] {name, bare, "minecraft:" + bare}) {
                    ok = Version.atLeast(1, 13) && BukkitHandler.optional(() -> Modern.setGameRule(w, candidate, value), false);
                    if (!ok) ok = w.isGameRule(candidate) && w.setGameRuleValue(candidate, value);
                    if (ok) break;
                }
                if (!ok) throw new IllegalArgumentException("the server doesn't accept " + name + " = " + value);
                applied.add(name);
            }
            JsonObject r = new JsonObject();
            r.add("applied", applied);
            return r;
        });
    }

    /** Turns a datapack on or off: Paper's datapack API, else the vanilla command (Spigot has no API). */
    JsonElement datapack(JsonObject req) throws Exception {
        String id = req.get("id").getAsString();
        boolean enable = req.get("enable").getAsBoolean();
        if (id.contains("\"") || id.contains("\n")) throw new IllegalArgumentException("invalid datapack");
        return Sync.global(plugin, () -> {
            boolean done = BukkitHandler.optional(() -> Modern.setDatapack(id, enable), false);
            if (!done) {
                Bukkit.dispatchCommand(Bukkit.getConsoleSender(), "minecraft:datapack " + (enable ? "enable" : "disable") + " \"" + id + "\"");
            }
            JsonObject r = new JsonObject();
            r.addProperty("api", done);
            return r;
        });
    }

    /** Kicks everyone (before the server stops for a world recreation). */
    @SuppressWarnings("deprecation")
    JsonElement kickAll(JsonObject req) throws Exception {
        String message = req.has("message") ? req.get("message").getAsString() : "The server is restarting.";
        return Sync.global(plugin, () -> {
            for (Player p : Bukkit.getOnlinePlayers()) p.kickPlayer(message);
            return new JsonObject();
        });
    }

    /** Writes players and every loaded world to disk (before a world download). */
    JsonElement saveAll() throws Exception {
        return Sync.global(plugin, () -> {
            Bukkit.savePlayers();
            for (org.bukkit.World w : Bukkit.getWorlds()) {
                try {
                    w.save();
                } catch (UnsupportedOperationException e) {
                    // Folia saves regions on their own threads
                }
            }
            return new JsonObject();
        });
    }

    // ---------------------------------------------------------------- players

    /** Op, deop and the whitelist: through the API when the server knows the player's name. */
    @SuppressWarnings("deprecation")
    static void permission(OfflinePlayer offline, String action, String name) {
        Player online = offline.getPlayer();
        OfflinePlayer target = online != null ? online : offline;
        // without a name the server would write an incomplete profile into ops.json/whitelist.json;
        // only the vanilla command can look the name up
        if (target.getName() == null) {
            if (name == null || !name.matches("[A-Za-z0-9_]{1,16}")) throw new IllegalArgumentException("player has no known name");
            String cmd;
            switch (action) {
                case "op":
                    cmd = "minecraft:op " + name;
                    break;
                case "deop":
                    cmd = "minecraft:deop " + name;
                    break;
                case "whitelist_add":
                    cmd = "minecraft:whitelist add " + name;
                    break;
                default:
                    cmd = "minecraft:whitelist remove " + name;
            }
            Bukkit.dispatchCommand(Bukkit.getConsoleSender(), cmd);
            return;
        }
        switch (action) {
            case "op":
                target.setOp(true);
                break;
            case "deop":
                target.setOp(false);
                break;
            case "whitelist_add":
                target.setWhitelisted(true);
                break;
            default:
                target.setWhitelisted(false);
        }
    }

    /** JSON text (as the panel sends it) as chat components. */
    static BaseComponent[] components(JsonElement json) {
        return components(json, null);
    }

    /**
     * JSON text as chat components; where the server can't read it, {@code plain} (or the text
     * inside the JSON) instead of the JSON itself.
     */
    static BaseComponent[] components(JsonElement json, String plain) {
        try {
            // hex colours came with 1.16: older servers refuse the whole text over one
            return ComponentSerializer.parse((Version.atLeast(1, 16) ? json : legacyColours(Json.copy(json))).toString());
        } catch (Throwable e) {
            try {
                return ComponentSerializer.parse(legacyColours(Json.copy(json)).toString());
            } catch (Throwable again) {
                return new BaseComponent[] {new TextComponent(plain != null ? plain : plainText(json))};
            }
        }
    }

    private static final String[] LEGACY_NAMES = {"black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray",
            "dark_gray", "blue", "green", "aqua", "red", "light_purple", "yellow", "white"};
    private static final int[] LEGACY_RGB = {0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xFFAA00, 0xAAAAAA,
            0x555555, 0x5555FF, 0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF};

    /** The named colour closest to "#rrggbb". */
    static String nearestLegacyColour(String hex) {
        int rgb;
        try {
            rgb = Integer.parseInt(hex.substring(1), 16);
        } catch (RuntimeException e) {
            return "white";
        }
        int r = rgb >> 16 & 0xff, g = rgb >> 8 & 0xff, b = rgb & 0xff, best = 15;
        long bestDistance = Long.MAX_VALUE;
        for (int i = 0; i < LEGACY_RGB.length; i++) {
            int dr = r - (LEGACY_RGB[i] >> 16 & 0xff), dg = g - (LEGACY_RGB[i] >> 8 & 0xff), db = b - (LEGACY_RGB[i] & 0xff);
            long distance = (long) dr * dr + (long) dg * dg + (long) db * db;
            if (distance < bestDistance) {
                bestDistance = distance;
                best = i;
            }
        }
        return LEGACY_NAMES[best];
    }

    /** Replaces every hex colour in a JSON text (in place) by the nearest of the sixteen named ones. */
    static JsonElement legacyColours(JsonElement json) {
        if (json.isJsonArray()) {
            for (JsonElement e : json.getAsJsonArray()) legacyColours(e);
        } else if (json.isJsonObject()) {
            JsonObject o = json.getAsJsonObject();
            if (o.has("color") && o.get("color").isJsonPrimitive() && o.get("color").getAsString().startsWith("#")) {
                o.addProperty("color", nearestLegacyColour(o.get("color").getAsString()));
            }
            for (String key : new String[] {"extra", "with"}) {
                if (o.has(key)) legacyColours(o.get(key));
            }
        }
        return json;
    }

    /** The words of a JSON text without any formatting. */
    static String plainText(JsonElement json) {
        StringBuilder sb = new StringBuilder();
        plainText(json, sb);
        return sb.toString();
    }

    private static void plainText(JsonElement json, StringBuilder out) {
        if (json == null || json.isJsonNull()) return;
        if (json.isJsonPrimitive()) {
            out.append(json.getAsString());
        } else if (json.isJsonArray()) {
            for (JsonElement e : json.getAsJsonArray()) plainText(e, out);
        } else {
            JsonObject o = json.getAsJsonObject();
            if (o.has("text") && o.get("text").isJsonPrimitive()) out.append(o.get("text").getAsString());
            else if (o.has("translate") && o.get("translate").isJsonPrimitive()) out.append(o.get("translate").getAsString());
            if (o.has("extra")) plainText(o.get("extra"), out);
        }
    }

    static void message(Player p, JsonElement json) {
        p.spigot().sendMessage(components(json));
    }

    /** Above the hotbar: Player.Spigot#sendMessage(ChatMessageType, BaseComponent...) from 1.9 on. */
    static void actionBar(Player p, JsonElement json) {
        try {
            Class<?> type = Class.forName("net.md_5.bungee.api.ChatMessageType");
            @SuppressWarnings({"unchecked", "rawtypes"})
            Object actionBar = Enum.valueOf((Class) type, "ACTION_BAR");
            Object spigot = p.spigot();
            Method m = spigot.getClass().getMethod("sendMessage", type, net.md_5.bungee.api.chat.BaseComponent[].class);
            m.setAccessible(true);
            m.invoke(spigot, actionBar, (Object) components(json));
        } catch (ClassNotFoundException | NoSuchMethodException e) {
            throw BridgeError.unsupported("action bar messages need Minecraft 1.9 or newer");
        } catch (ReflectiveOperationException e) {
            Throwable cause = e.getCause() != null ? e.getCause() : e;
            throw new IllegalStateException("action bar: " + cause.getMessage(), cause);
        }
    }

    /** Titles as legacy text (§ codes, §x hex on 1.16+): the title API that exists on every version. */
    static void title(Player p, JsonElement title, JsonElement subtitle, int fadeIn, int stay, int fadeOut) {
        String t = TextComponent.toLegacyText(components(title));
        String s = subtitle != null ? TextComponent.toLegacyText(components(subtitle)) : "";
        // 1.11+
        if (call(p, "sendTitle", new Class<?>[] {String.class, String.class, int.class, int.class, int.class}, t, s, fadeIn, stay, fadeOut)) return;
        // 1.8–1.10 (default timings)
        if (call(p, "sendTitle", new Class<?>[] {String.class, String.class}, t, s)) return;
        throw BridgeError.unsupported("this server has no title API");
    }
}
