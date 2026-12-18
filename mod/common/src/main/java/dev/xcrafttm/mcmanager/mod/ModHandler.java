package dev.xcrafttm.mcmanager.mod;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.mojang.brigadier.CommandDispatcher;
import com.mojang.brigadier.arguments.StringArgumentType;
import com.mojang.brigadier.tree.LiteralCommandNode;
import dev.xcrafttm.mcmanager.common.BridgeError;
import dev.xcrafttm.mcmanager.common.BridgeServer;
import dev.xcrafttm.mcmanager.common.Budget;
import dev.xcrafttm.mcmanager.common.ChatLog;
import dev.xcrafttm.mcmanager.common.Json;
import dev.xcrafttm.mcmanager.common.MainThreadCall;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.commands.Commands;
import net.minecraft.core.BlockPos;
import net.minecraft.network.chat.Component;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.Difficulty;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.border.WorldBorder;
import net.minecraft.world.level.levelgen.Heightmap;

import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.TimeUnit;
import java.util.function.Supplier;
import java.util.logging.Logger;

/**
 * The helper mod's side of the panel protocol, the same for Fabric (and Quilt), Forge and NeoForge
 * and every Minecraft version: what differs between versions lives in {@link Game} (one source,
 * `//#if MC ...` blocks resolved by the build).
 *
 * Everything goes through the server's own Java API: the player list, saving and loading players
 * (the panel edits player files and inventories itself, between a save and a load), bans, ops and
 * the whitelist, titles, server settings, world settings, game rules and datapacks, chat.
 */
public final class ModHandler {
    private final MinecraftServer server;
    private final String platform;
    private final Logger logger;
    private final long startedAt = System.currentTimeMillis();
    public final ChatLog chat = new ChatLog();
    private BridgeServer bridge;
    /** When each player was last saved for a read (see {@link #save}). */
    private final Map<UUID, Long> lastSave = new ConcurrentHashMap<>();

    public ModHandler(MinecraftServer server, String platform, Logger logger) {
        this.server = server;
        this.platform = platform;
        this.logger = logger;
    }

    // ---------------------------------------------------------------- lifecycle

    public void start(Path jar, String version) {
        JsonObject hello = new JsonObject();
        hello.addProperty("protocol", BridgeServer.PROTOCOL);
        hello.addProperty("plugin_version", version);
        try {
            hello.addProperty("jar_sha256", BridgeServer.sha256(jar));
        } catch (Exception ignored) {
        }
        hello.addProperty("platform", platform);
        hello.addProperty("software", platform.equals("neoforge") ? "NeoForge" : platform.substring(0, 1).toUpperCase(Locale.ROOT) + platform.substring(1));
        hello.addProperty("software_version", server.getServerVersion());
        hello.addProperty("minecraft_version", server.getServerVersion());
        hello.addProperty("data_version", Game.dataVersion());
        JsonArray caps = new JsonArray();
        for (String c : new String[] {"players", "inventory", "actions", "chat", "private_chat", "save", "load", "update", "surface", "registry", "settings"}) caps.add(c);
        hello.add("capabilities", caps);
        // the server folder (where the panel connects)
        Path root = Paths.get("").toAbsolutePath();
        bridge = new BridgeServer(root, logger, hello, this::handle);
        try {
            bridge.start();
        } catch (java.io.IOException e) {
            throw new IllegalStateException("could not open the panel socket: " + e.getMessage(), e);
        }
    }

    public void stop() {
        if (bridge != null) bridge.stop();
    }

    /** A player's chat line (after other mods could cancel it). */
    public void onChat(ServerPlayer player, String message) {
        chat.add("player", player.getUUID(), Game.name(player), message);
    }

    // ---------------------------------------------------------------- dispatch

    /**
     * Runs on the server thread and waits for the result. Through {@link java.util.concurrent.Executor#execute}
     * (the server is one), which every version has under the same name; requests come from the
     * bridge's own threads, never the server thread.
     *
     * The wait is as long as the request allows (the panel's {@code timeout_ms}, 8 s without one,
     * see {@link Budget}). Work the server didn't start by then is abandoned and never runs (the
     * panel is told {@code not_run}); work that has started finishes ({@code still_running}).
     */
    private <T> T sync(Supplier<T> task) throws Exception {
        MainThreadCall<T> call = new MainThreadCall<>(task::get);
        ((java.util.concurrent.Executor) server).execute(call);
        return call.await();
    }

    private <T> T syncChecked(java.util.concurrent.Callable<T> task) throws Exception {
        MainThreadCall<T> call = new MainThreadCall<>(task);
        ((java.util.concurrent.Executor) server).execute(call);
        return call.await();
    }

    private JsonElement handle(String type, JsonObject req) throws Exception {
        switch (type) {
            case "ping":
                return new JsonObject();
            case "info":
                return sync(this::info);
            case "players":
                return sync(() -> players(req.has("minimal") && req.get("minimal").getAsBoolean()));
            case "player.inventory":
                return syncChecked(() -> inventory(req));
            case "player.save":
                return sync(() -> save(req));
            case "player.load":
                return sync(() -> load(req));
            case "player.update":
                return sync(() -> update(req));
            case "player.action":
                return sync(() -> action(req));
            case "chat.history":
                return chat.since(req.has("since") ? req.get("since").getAsLong() : 0);
            case "chat.send":
                return sync(() -> chatSend(req));
            case "chat.private":
                return sync(() -> chatPrivate(req));
            // off the server thread: offline users load from LuckPerms' storage
            case "luckperms.lookup":
                return dev.xcrafttm.mcmanager.common.LuckPermsLookup.lookup(req.getAsJsonArray("uuids"), getClass().getClassLoader());
            case "world.surface":
                return sync(() -> surface(req));
            case "registry.enchantments":
                return sync(() -> Game.enchantments(server));
            case "server.settings":
                return sync(() -> serverSettings(req));
            case "server.kick_all":
                return sync(() -> kickAll(req));
            case "server.save":
                return sync(() -> {
                    server.getPlayerList().saveAll();
                    server.saveAllChunks(true, true, true);
                    return new JsonObject();
                });
            case "world.settings":
                return sync(() -> worldSettings(req));
            case "world.gamerules.set":
                return sync(() -> setGameRules(req));
            case "world.datapack":
                return datapack(req);
            // live inventories and the full player view come from the player file (saved first)
            default:
                throw BridgeError.unsupported("not supported by the helper mod: " + type);
        }
    }

    // ---------------------------------------------------------------- info

    private JsonObject serverInfo() {
        JsonObject s = new JsonObject();
        s.addProperty("name", platform);
        s.addProperty("version", server.getServerVersion());
        s.addProperty("minecraft_version", server.getServerVersion());
        s.addProperty("max_players", server.getMaxPlayers());
        s.addProperty("online_players", server.getPlayerCount());
        s.addProperty("motd", server.getMotd());
        s.addProperty("uptime_ms", System.currentTimeMillis() - startedAt);
        double mspt = Game.mspt(server);
        s.addProperty("mspt", Math.round(mspt * 100.0) / 100.0);
        double tps = Math.min(20.0, mspt <= 0 ? 20.0 : 1000.0 / mspt);
        JsonArray t = new JsonArray();
        for (int i = 0; i < 3; i++) t.add(Math.round(tps * 100.0) / 100.0);
        s.add("tps", t);
        Runtime rt = Runtime.getRuntime();
        s.addProperty("memory_used", rt.totalMemory() - rt.freeMemory());
        s.addProperty("memory_max", rt.maxMemory());
        return s;
    }

    private JsonObject info() {
        JsonObject o = serverInfo();
        JsonArray worlds = new JsonArray();
        for (ServerLevel level : server.getAllLevels()) {
            JsonObject j = new JsonObject();
            j.addProperty("name", Game.dimension(level));
            j.addProperty("dimension", Game.dimension(level));
            j.addProperty("players", level.players().size());
            j.addProperty("storm", level.isRaining());
            j.addProperty("thunder", level.isThundering());
            BlockPos spawn = Game.spawn(level);
            JsonArray pos = new JsonArray();
            pos.add(spawn.getX());
            pos.add(spawn.getY());
            pos.add(spawn.getZ());
            j.add("spawn", pos);
            WorldBorder b = level.getWorldBorder();
            JsonObject border = new JsonObject();
            border.addProperty("center_x", b.getCenterX());
            border.addProperty("center_z", b.getCenterZ());
            border.addProperty("size", b.getSize());
            border.addProperty("damage_per_block", Game.borderDamage(b));
            border.addProperty("safe_zone", Game.borderSafeZone(b));
            border.addProperty("warning_blocks", Game.borderWarningBlocks(b));
            border.addProperty("warning_time", Game.borderWarningTime(b));
            j.add("border", border);
            worlds.add(j);
        }
        o.add("worlds", worlds);
        return o;
    }

    private JsonObject summary(ServerPlayer p) {
        JsonObject o = new JsonObject();
        o.addProperty("uuid", p.getUUID().toString());
        o.addProperty("name", Game.name(p));
        o.addProperty("display_name", p.getDisplayName().getString());
        ServerLevel level = Game.level(p);
        o.addProperty("world", Game.dimension(level));
        o.addProperty("dimension", Game.dimension(level));
        JsonArray pos = new JsonArray();
        pos.add(p.getX());
        pos.add(p.getY());
        pos.add(p.getZ());
        o.add("pos", pos);
        o.addProperty("yaw", Game.yaw(p));
        o.addProperty("pitch", Game.pitch(p));
        o.addProperty("gamemode", p.gameMode.getGameModeForPlayer().getName());
        o.addProperty("health", p.getHealth());
        o.addProperty("max_health", p.getMaxHealth());
        o.addProperty("food", p.getFoodData().getFoodLevel());
        o.addProperty("xp_level", p.experienceLevel);
        o.addProperty("op", Game.isOp(server, p));
        o.addProperty("whitelisted", Game.isWhitelisted(server, p));
        o.addProperty("ping", Game.latency(p));
        return o;
    }

    private JsonObject positionSummary(ServerPlayer p) {
        JsonObject o = new JsonObject();
        o.addProperty("uuid", p.getUUID().toString());
        o.addProperty("dimension", Game.dimension(Game.level(p)));
        JsonArray pos = new JsonArray();
        pos.add(p.getX());
        pos.add(p.getY());
        pos.add(p.getZ());
        o.add("pos", pos);
        o.addProperty("yaw", Game.yaw(p));
        return o;
    }

    private JsonObject players(boolean minimal) {
        JsonObject o = new JsonObject();
        JsonArray list = new JsonArray();
        if (minimal) {
            for (ServerPlayer p : server.getPlayerList().getPlayers()) list.add(positionSummary(p));
            o.add("players", list);
            return o;
        }
        for (ServerPlayer p : server.getPlayerList().getPlayers()) list.add(summary(p));
        o.add("players", list);
        o.add("server", serverInfo());
        return o;
    }

    /** Applies inventory operations directly on the live player on the server thread (no file round trip). */
    private JsonObject inventory(JsonObject req) throws Exception {
        ServerPlayer p = player(req);
        JsonArray ops = req.getAsJsonArray("ops");
        if (ops == null) return new JsonObject();
        // parse and validate every operation before mutating any slot
        java.util.List<Runnable> actions = new java.util.ArrayList<>(ops.size());
        for (JsonElement el : ops) {
            JsonObject op = el.getAsJsonObject();
            String kind = op.get("op").getAsString();
            switch (kind) {
                case "set": {
                    String slot = op.get("slot").getAsString();
                    Game.validateSlot(slot);
                    net.minecraft.world.item.ItemStack stack = net.minecraft.world.item.ItemStack.EMPTY;
                    if (op.has("item") && !op.get("item").isJsonNull()) {
                        JsonObject itemObj = op.getAsJsonObject("item");
                        if (!itemObj.has("nbt") || itemObj.get("nbt").isJsonNull()) {
                            throw new IllegalArgumentException("missing item NBT");
                        }
                        byte[] bytes = java.util.Base64.getDecoder().decode(itemObj.get("nbt").getAsString());
                        stack = Game.itemFromNbt(server, bytes);
                    }
                    final net.minecraft.world.item.ItemStack toSet = stack;
                    actions.add(() -> Game.setSlot(p, slot, toSet.copy()));
                    break;
                }
                case "move": {
                    String from = op.get("from").getAsString();
                    String to = op.get("to").getAsString();
                    Game.validateSlot(from);
                    Game.validateSlot(to);
                    actions.add(() -> {
                        net.minecraft.world.item.ItemStack a = Game.getSlot(p, from).copy();
                        net.minecraft.world.item.ItemStack b = Game.getSlot(p, to).copy();
                        Game.setSlot(p, to, a);
                        Game.setSlot(p, from, b);
                    });
                    break;
                }
                case "clear": {
                    String target = op.get("target").getAsString();
                    if (!target.equals("inventory") && !target.equals("ender") && !target.equals("armor") && !target.equals("all")) {
                        throw new IllegalArgumentException("unknown clear target: " + target);
                    }
                    actions.add(() -> {
                        if (target.equals("inventory") || target.equals("all")) {
                            for (int i = 0; i < 36; i++) Game.setSlot(p, "inv:" + i, net.minecraft.world.item.ItemStack.EMPTY);
                        }
                        if (target.equals("armor") || target.equals("all")) {
                            for (String s : new String[] {"armor:feet", "armor:legs", "armor:chest", "armor:head", "offhand"}) {
                                Game.setSlot(p, s, net.minecraft.world.item.ItemStack.EMPTY);
                            }
                        }
                        if (target.equals("ender") || target.equals("all")) {
                            for (int i = 0; i < 27; i++) Game.setSlot(p, "ender:" + i, net.minecraft.world.item.ItemStack.EMPTY);
                        }
                    });
                    break;
                }
                default:
                    throw BridgeError.unsupported("unknown inventory op: " + kind);
            }
        }
        for (Runnable action : actions) action.run();
        Game.broadcastInventory(p);
        // keep the player's file fresh so the next read shows the change right away
        lastSave.put(p.getUUID(), System.currentTimeMillis());
        Game.savePlayer(server, p);
        return new JsonObject();
    }

    private ServerPlayer player(JsonObject req) {
        ServerPlayer p = server.getPlayerList().getPlayer(UUID.fromString(req.get("uuid").getAsString()));
        if (p == null) throw new IllegalStateException("player is not online");
        return p;
    }

    // ---------------------------------------------------------------- save / load / update

    private JsonElement save(JsonObject req) {
        UUID uuid = UUID.fromString(req.get("uuid").getAsString());
        ServerPlayer p = server.getPlayerList().getPlayer(uuid);
        if (p == null) {
            lastSave.remove(uuid);
            return new JsonObject();
        }
        boolean force = req.has("force") && req.get("force").getAsBoolean();
        // reads save a player at most every 2 s; edits (force) always save
        long now = System.currentTimeMillis();
        Long last = lastSave.get(uuid);
        if (!force && last != null && now - last < 2000) return new JsonObject();
        if (lastSave.size() > 512) lastSave.clear();
        lastSave.put(uuid, now);
        Game.savePlayer(server, p);
        return new JsonObject();
    }

    /** Applies the player file to the online player (after the panel edited it) and sends the client what changed. */
    private JsonElement load(JsonObject req) {
        ServerPlayer p = player(req);
        Game.loadPlayer(server, p);
        Game.teleport(p, Game.level(p), p.getX(), p.getY(), p.getZ(), Game.yaw(p), Game.pitch(p));
        server.getPlayerList().sendAllPlayerInfo(p);
        Game.sendEffects(server, p);
        p.onUpdateAbilities();
        Game.syncInventory(p);
        return new JsonObject();
    }

    private static boolean has(JsonObject o, String key) {
        return o.has(key) && !o.get(key).isJsonNull();
    }

    private JsonElement update(JsonObject req) {
        ServerPlayer p = player(req);
        JsonObject patch = req.getAsJsonObject("patch");
        if (patch == null) return new JsonObject();
        if (has(patch, "gamemode")) p.setGameMode(GameType.byName(patch.get("gamemode").getAsString()));
        if (has(patch, "health")) {
            double health = patch.get("health").getAsDouble();
            // 0 is a death like any other (drops, death screen, respawn), not a health value
            if (health <= 0) Game.kill(p);
            else p.setHealth((float) Math.min(p.getMaxHealth(), health));
        }
        if (has(patch, "food")) p.getFoodData().setFoodLevel(patch.get("food").getAsInt());
        if (has(patch, "saturation")) Game.setSaturation(p, patch.get("saturation").getAsFloat());
        if (has(patch, "xp_level")) p.setExperienceLevels(patch.get("xp_level").getAsInt());
        if (has(patch, "xp_progress")) {
            p.experienceProgress = Math.max(0f, Math.min(0.9999f, patch.get("xp_progress").getAsFloat()));
            p.setExperienceLevels(p.experienceLevel);
        }
        if (has(patch, "absorption")) p.setAbsorptionAmount(patch.get("absorption").getAsFloat());
        if (has(patch, "fire")) p.setRemainingFireTicks(patch.get("fire").getAsInt());
        if (has(patch, "air")) p.setAirSupply(patch.get("air").getAsInt());
        boolean abilities = false;
        if (has(patch, "may_fly")) {
            Game.abilities(p).mayfly = patch.get("may_fly").getAsBoolean();
            if (!Game.abilities(p).mayfly) Game.abilities(p).flying = false;
            abilities = true;
        }
        if (has(patch, "flying")) {
            boolean fly = patch.get("flying").getAsBoolean();
            if (fly) Game.abilities(p).mayfly = true;
            Game.abilities(p).flying = fly;
            abilities = true;
        }
        if (has(patch, "invulnerable")) {
            Game.abilities(p).invulnerable = patch.get("invulnerable").getAsBoolean();
            abilities = true;
        }
        if (has(patch, "walk_speed")) {
            Game.setSpeed(p, false, patch.get("walk_speed").getAsFloat());
            abilities = true;
        }
        if (has(patch, "fly_speed")) {
            Game.setSpeed(p, true, patch.get("fly_speed").getAsFloat());
            abilities = true;
        }
        if (abilities) p.onUpdateAbilities();
        if (has(patch, "effects")) {
            p.removeAllEffects();
            for (JsonElement el : patch.getAsJsonArray("effects")) {
                JsonObject e = el.getAsJsonObject();
                int duration = has(e, "duration") ? e.get("duration").getAsInt() : 600;
                int amplifier = has(e, "amplifier") ? e.get("amplifier").getAsInt() : 0;
                boolean ambient = has(e, "ambient") && e.get("ambient").getAsBoolean();
                boolean particles = !has(e, "show_particles") || e.get("show_particles").getAsBoolean();
                boolean icon = !has(e, "show_icon") || e.get("show_icon").getAsBoolean();
                MobEffectInstance effect = Game.effect(server, e.get("id").getAsString(), duration, amplifier, ambient, particles, icon);
                if (effect == null) throw new IllegalArgumentException("unknown effect " + e.get("id").getAsString());
                p.addEffect(effect);
            }
        }
        if (has(patch, "location")) {
            JsonObject l = patch.getAsJsonObject("location");
            ServerLevel target = has(l, "dimension") ? level(l.get("dimension").getAsString()) : Game.level(p);
            if (target == null) throw new IllegalArgumentException("unknown dimension");
            float yaw = has(l, "yaw") ? l.get("yaw").getAsFloat() : Game.yaw(p);
            Game.teleport(p, target, l.get("x").getAsDouble(), l.get("y").getAsDouble(), l.get("z").getAsDouble(), yaw, Game.pitch(p));
        }
        if (has(patch, "selected_slot")) {
            // the inventory's selected slot follows the client; leave it to the file round trip
            throw BridgeError.unsupported("not supported by the helper mod: selected_slot");
        }
        return new JsonObject();
    }

    private ServerLevel level(String dimension) {
        if (dimension == null) return server.overworld();
        for (ServerLevel l : server.getAllLevels()) if (Game.dimension(l).equals(dimension)) return l;
        return null;
    }

    // ---------------------------------------------------------------- actions

    private static Component reasonOr(String reason, String fallback) {
        return Game.literal(reason == null ? fallback : reason.replace('\n', ' ').replace('\r', ' '));
    }

    private JsonElement action(JsonObject req) {
        JsonObject a = req.getAsJsonObject("action");
        String kind = a.get("action").getAsString();
        String name = has(req, "name") ? req.get("name").getAsString() : null;
        UUID uuid = has(req, "uuid") ? UUID.fromString(req.get("uuid").getAsString()) : null;
        ServerPlayer online = uuid != null ? server.getPlayerList().getPlayer(uuid) : null;
        if (online != null) name = Game.name(online);
        String reason = has(a, "reason") ? a.get("reason").getAsString() : null;
        switch (kind) {
            case "kick":
                requireOnline(online).connection.disconnect(reasonOr(reason, "Kicked by an operator."));
                break;
            case "ban": {
                Date expires = has(a, "duration_minutes") ? new Date(System.currentTimeMillis() + a.get("duration_minutes").getAsLong() * 60_000L) : null;
                Game.ban(server, uuid, name, reason == null ? "Banned by an operator." : reason, expires);
                if (online != null) online.connection.disconnect(reasonOr(reason, "You are banned from this server."));
                break;
            }
            case "unban":
                Game.unban(server, uuid, name);
                break;
            case "ban_ip": {
                ServerPlayer p = requireOnline(online);
                String ip = p.getIpAddress();
                server.getPlayerList().getIpBans().add(new net.minecraft.server.players.IpBanListEntry(ip, null, "Panel", null, reason == null ? "Banned by an operator." : reason));
                p.connection.disconnect(reasonOr(reason, "You are banned from this server."));
                break;
            }
            case "op":
            case "deop":
            case "whitelist_add":
            case "whitelist_remove":
                Game.permission(server, kind, uuid, name);
                break;
            case "message":
                Game.send(requireOnline(online), Game.component(server, a.get("message")));
                break;
            case "action_bar":
                Game.actionBar(requireOnline(online), Game.component(server, a.get("message")));
                break;
            case "title": {
                ServerPlayer p = requireOnline(online);
                int in = has(a, "fade_in") ? a.get("fade_in").getAsInt() : 10;
                int stay = has(a, "stay") ? a.get("stay").getAsInt() : 70;
                int out = has(a, "fade_out") ? a.get("fade_out").getAsInt() : 20;
                Game.title(p, Game.component(server, a.get("title")), has(a, "subtitle") ? Game.component(server, a.get("subtitle")) : null, in, stay, out);
                break;
            }
            case "kill":
                Game.kill(requireOnline(online));
                break;
            case "heal": {
                ServerPlayer p = requireOnline(online);
                p.setHealth(p.getMaxHealth());
                p.clearFire();
                break;
            }
            case "feed": {
                ServerPlayer p = requireOnline(online);
                p.getFoodData().setFoodLevel(20);
                Game.setSaturation(p, 20f);
                break;
            }
            case "clear_effects":
                requireOnline(online).removeAllEffects();
                break;
            case "strike":
                Game.strike(requireOnline(online));
                break;
            case "teleport_to_player": {
                ServerPlayer p = requireOnline(online);
                ServerPlayer target = server.getPlayerList().getPlayer(UUID.fromString(a.get("target").getAsString()));
                if (target == null) throw new IllegalStateException("the target is not online");
                Game.teleport(p, Game.level(target), target.getX(), target.getY(), target.getZ(), Game.yaw(target), Game.pitch(target));
                break;
            }
            case "teleport_to_spawn": {
                ServerPlayer p = requireOnline(online);
                ServerLevel overworld = server.overworld();
                BlockPos spawn = Game.spawn(overworld);
                Game.teleport(p, overworld, spawn.getX() + 0.5, spawn.getY(), spawn.getZ() + 0.5, Game.yaw(p), Game.pitch(p));
                break;
            }
            default:
                throw BridgeError.unsupported("not supported by the helper mod: " + kind);
        }
        return new JsonObject();
    }

    private static ServerPlayer requireOnline(ServerPlayer p) {
        if (p == null) throw new IllegalStateException("player is not online");
        return p;
    }

    // ---------------------------------------------------------------- server and worlds

    private JsonElement serverSettings(JsonObject req) {
        JsonArray live = new JsonArray();
        for (Map.Entry<String, JsonElement> e : req.getAsJsonObject("properties").entrySet()) {
            String v = e.getValue().getAsString();
            boolean done;
            switch (e.getKey()) {
                case "difficulty":
                    server.setDifficulty(Difficulty.byName(v), true);
                    done = true;
                    break;
                case "gamemode":
                    server.setDefaultGameType(GameType.byName(v));
                    done = true;
                    break;
                case "white-list":
                    Game.setWhitelist(server, Boolean.parseBoolean(v));
                    done = true;
                    break;
                case "enforce-whitelist":
                    server.setEnforceWhitelist(Boolean.parseBoolean(v));
                    done = true;
                    break;
                case "motd":
                    server.setMotd(v);
                    done = true;
                    break;
                case "view-distance":
                    server.getPlayerList().setViewDistance(Integer.parseInt(v));
                    done = true;
                    break;
                case "simulation-distance":
                    done = Game.setSimulationDistance(server, Integer.parseInt(v));
                    break;
                case "player-idle-timeout":
                    server.setPlayerIdleTimeout(Integer.parseInt(v));
                    done = true;
                    break;
                case "pvp":
                    done = Game.setPvp(server, Boolean.parseBoolean(v));
                    break;
                default:
                    // read at startup only
                    done = false;
            }
            if (done) live.add(e.getKey());
        }
        JsonObject r = new JsonObject();
        r.add("live", live);
        return r;
    }

    private JsonElement kickAll(JsonObject req) {
        String message = has(req, "message") ? req.get("message").getAsString() : "The server is restarting.";
        for (ServerPlayer p : new ArrayList<>(server.getPlayerList().getPlayers())) p.connection.disconnect(Game.literal(message));
        return new JsonObject();
    }

    private JsonElement worldSettings(JsonObject req) {
        ServerLevel level = level(has(req, "dimension") ? req.get("dimension").getAsString() : null);
        if (level == null) throw new IllegalArgumentException("unknown world");
        JsonObject a = req.getAsJsonObject("action");
        switch (a.get("action").getAsString()) {
            case "time":
                Game.setTime(server, level, time(a.get("value").getAsString()));
                break;
            case "weather": {
                String v = a.get("value").getAsString();
                // like /weather: a random 5–15 minutes
                int ticks = (300 + (int) (Math.random() * 600)) * 20;
                Game.setWeather(server, level, v, ticks);
                break;
            }
            case "spawn":
                Game.setSpawn(level, new BlockPos(a.get("x").getAsInt(), a.get("y").getAsInt(), a.get("z").getAsInt()));
                break;
            case "border": {
                WorldBorder b = level.getWorldBorder();
                if (has(a, "center_x") || has(a, "center_z")) {
                    b.setCenter(has(a, "center_x") ? a.get("center_x").getAsDouble() : b.getCenterX(), has(a, "center_z") ? a.get("center_z").getAsDouble() : b.getCenterZ());
                }
                if (has(a, "size")) {
                    long seconds = has(a, "seconds") ? a.get("seconds").getAsLong() : 0;
                    if (seconds > 0) Game.borderLerp(level, b, a.get("size").getAsDouble(), seconds);
                    else b.setSize(a.get("size").getAsDouble());
                }
                if (has(a, "damage_per_block")) Game.setBorderDamage(b, a.get("damage_per_block").getAsDouble());
                if (has(a, "safe_zone")) Game.setBorderSafeZone(b, a.get("safe_zone").getAsDouble());
                if (has(a, "warning_blocks")) Game.setBorderWarningBlocks(b, a.get("warning_blocks").getAsInt());
                if (has(a, "warning_time")) Game.setBorderWarningTime(b, a.get("warning_time").getAsInt());
                break;
            }
            default:
                throw BridgeError.unsupported("unknown world action");
        }
        return new JsonObject();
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

    /** Vanilla keeps one set of game rules for the whole server. */
    private JsonElement setGameRules(JsonObject req) {
        JsonArray applied = new JsonArray();
        for (Map.Entry<String, JsonElement> e : req.getAsJsonObject("rules").entrySet()) {
            String name = e.getKey().startsWith("minecraft:") ? e.getKey().substring(10) : e.getKey();
            if (!Game.setGameRule(server, name, e.getValue().getAsString())) {
                throw new IllegalArgumentException("the server doesn't accept " + e.getKey() + " = " + e.getValue().getAsString());
            }
            applied.add(e.getKey());
        }
        JsonObject r = new JsonObject();
        r.add("applied", applied);
        return r;
    }

    /** Turns a datapack on or off and reloads, like /datapack. */
    private JsonElement datapack(JsonObject req) throws Exception {
        String id = req.get("id").getAsString();
        boolean enable = req.get("enable").getAsBoolean();
        java.util.concurrent.CompletableFuture<Void> reload = sync(() -> {
            net.minecraft.server.packs.repository.PackRepository repo = server.getPackRepository();
            repo.reload();
            List<String> selected = new ArrayList<>(repo.getSelectedIds());
            if (enable) {
                if (repo.getPack(id) == null) throw new IllegalArgumentException("unknown datapack " + id);
                if (!selected.contains(id)) selected.add(id);
            } else {
                selected.remove(id);
            }
            return server.reloadResources(selected);
        });
        // the reload goes on by itself; the panel sends the time it gives a datapack change
        try {
            reload.get(Budget.remainingMs(), TimeUnit.MILLISECONDS);
        } catch (java.util.concurrent.TimeoutException e) {
            throw BridgeError.stillRunning();
        }
        return new JsonObject();
    }

    // ---------------------------------------------------------------- chat

    private JsonElement chatSend(JsonObject req) {
        String name = req.get("name").getAsString();
        String message = req.get("message").getAsString();
        if (message.trim().isEmpty() || message.length() > 256 || name.length() > 64) throw new IllegalArgumentException("invalid message");
        JsonArray text = new JsonArray();
        text.add("");
        text.add(text("[Panel] ", "aqua"));
        text.add(text("<" + name + "> ", "white"));
        JsonObject body;
        if (req.has("component") && req.get("component").isJsonObject()) {
            body = Json.copy(req.get("component").getAsJsonObject());
        } else {
            body = text(message, "white");
        }
        if (!body.has("color")) body.addProperty("color", "white");
        text.add(body);
        Game.broadcast(server, Game.component(server, text));
        logger.info("[Panel] <" + name + "> " + message);
        chat.add("panel", null, name, message, req.has("component") && req.get("component").isJsonObject() ? req.get("component") : null);
        return new JsonObject();
    }

    private static JsonObject text(String text, String color) {
        JsonObject o = new JsonObject();
        o.addProperty("text", text);
        o.addProperty("color", color);
        return o;
    }

    /** A panel user writing to one player: "[Panel] Name → you: message [Reply]". */
    private JsonElement chatPrivate(JsonObject req) {
        UUID uuid = UUID.fromString(req.get("uuid").getAsString());
        String name = req.get("name").getAsString();
        String message = req.get("message").getAsString();
        if (message.trim().isEmpty() || message.length() > 256 || name.length() > 64) throw new IllegalArgumentException("invalid message");
        ServerPlayer p = server.getPlayerList().getPlayer(uuid);
        if (p == null) throw new IllegalStateException("player is not online");
        JsonElement given = req.has("component") && req.get("component").isJsonObject() ? req.get("component") : null;
        JsonObject body = given != null ? Json.copy(given.getAsJsonObject()) : text(message, "white");
        if (!body.has("color")) body.addProperty("color", "white");
        JsonArray line = new JsonArray();
        line.add("");
        line.add(text("[Panel] ", "aqua"));
        line.add(text(name + " → you: ", "gray"));
        line.add(body);
        line.add(Game.replyButton(name));
        Game.send(p, Game.component(server, line));
        logger.info("[Panel] " + name + " -> " + Game.name(p) + ": " + message);
        contacted.add(uuid);
        chat.add("private_out", null, name, message, given, uuid, Game.name(p));
        return new JsonObject();
    }

    private final Map<UUID, Long> lastReply = new ConcurrentHashMap<>();
    /** Players somebody from the panel wrote to since the server started: only they have anyone to answer. */
    private final java.util.Set<UUID> contacted = ConcurrentHashMap.newKeySet();

    /** /panelreply <message>: a player answering the panel. */
    private void reply(ServerPlayer p, String raw) {
        // not a second chat channel into the panel: an answer needs a message to answer
        if (!contacted.contains(p.getUUID())) {
            Game.send(p, Game.component(server, text("Nobody from the panel has written to you.", "gray")));
            return;
        }
        long now = System.currentTimeMillis();
        Long before = lastReply.put(p.getUUID(), now);
        if (before != null && now - before < 1500) {
            Game.send(p, Game.component(server, text("Slow down a little.", "red")));
            return;
        }
        String message = raw.replaceAll("§.", "").replaceAll("\\p{Cntrl}", "").trim();
        if (message.isEmpty()) return;
        if (message.length() > 256) message = message.substring(0, 256);
        String name = Game.name(p);
        chat.add("private_in", p.getUUID(), name, message, null, null, null);
        logger.info(name + " -> [Panel]: " + message);
        JsonArray line = new JsonArray();
        line.add("");
        line.add(text("[Panel] ", "aqua"));
        line.add(text("you → panel: ", "gray"));
        line.add(text(message, "white"));
        Game.send(p, Game.component(server, line));
    }

    /**
     * Registers /panelreply (and /preply) on a command dispatcher. Loaders call this whenever the
     * server builds its commands (start and /reload); the handler may not exist yet at that point.
     */
    public static void registerCommands(CommandDispatcher<CommandSourceStack> dispatcher, Supplier<ModHandler> handler) {
        LiteralCommandNode<CommandSourceStack> node = dispatcher.register(Commands.literal("panelreply")
                // 26.4 only takes the game's own argument types; plain Brigadier ones stop the server.
                //#if MC >= 26.4
                .then(Commands.argument("message", net.minecraft.commands.arguments.StringArgument.greedyString()).executes(c -> {
                //#else
                .then(Commands.argument("message", StringArgumentType.greedyString()).executes(c -> {
                //#endif
                    ModHandler h = handler.get();
                    ServerPlayer p = Game.sourcePlayer(c.getSource());
                    if (h == null || p == null) return 0;
                    h.reply(p, StringArgumentType.getString(c, "message"));
                    return 1;
                })));
        dispatcher.register(Commands.literal("preply").redirect(node));
    }

    // ---------------------------------------------------------------- world, registries

    private JsonElement surface(JsonObject req) {
        ServerLevel l = level(has(req, "dimension") ? req.get("dimension").getAsString() : null);
        if (l == null) throw new IllegalArgumentException("unknown dimension");
        int x = req.get("x").getAsInt(), z = req.get("z").getAsInt();
        JsonObject r = new JsonObject();
        // a chunk that isn't loaded is not loaded for this: `y: null`, and the panel reads the region file
        if (l.getChunkSource().getChunkNow(x >> 4, z >> 4) == null && !l.hasChunk(x >> 4, z >> 4)) {
            r.add("y", JsonNull.INSTANCE);
            return r;
        }
        if (l.dimensionType().hasCeiling()) {
            // the Nether: below the bedrock roof, the highest spot with two free blocks above solid ground
            int y = 64;
            for (int i = 120; i > Game.minY(l); i--) {
                if (Game.isAir(l, new BlockPos(x, i, z)) && Game.isAir(l, new BlockPos(x, i + 1, z)) && Game.isSolid(l, new BlockPos(x, i - 1, z))) {
                    y = i;
                    break;
                }
            }
            r.addProperty("y", y);
            return r;
        }
        r.addProperty("y", l.getHeight(Heightmap.Types.MOTION_BLOCKING_NO_LEAVES, x, z));
        return r;
    }

}
