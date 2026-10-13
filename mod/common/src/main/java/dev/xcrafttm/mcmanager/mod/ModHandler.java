package dev.xcrafttm.mcmanager.mod;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.serialization.JsonOps;
import dev.xcrafttm.mcmanager.common.BridgeServer;
import dev.xcrafttm.mcmanager.common.ChatLog;
import com.mojang.brigadier.CommandDispatcher;
import com.mojang.brigadier.arguments.StringArgumentType;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.commands.Commands;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.resources.RegistryOps;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.server.players.NameAndId;
import net.minecraft.server.players.PlayerList;
import net.minecraft.util.ProblemReporter;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.entity.Relative;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.border.WorldBorder;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.storage.TagValueInput;

import java.lang.reflect.Method;
import java.nio.file.Path;
import java.util.Locale;
import java.util.Optional;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.TimeUnit;
import java.util.function.Supplier;
import java.util.logging.Logger;

/**
 * The helper mod's side of the panel protocol, the same for Fabric (and Quilt), Forge and NeoForge.
 *
 * It keeps to what the server's own classes offer: the player list, saving and loading players
 * (the panel edits player files and inventories itself, between a save and a load), actions through
 * the game's commands, chat, world info and registries.
 */
public final class ModHandler {
    private final MinecraftServer server;
    private final String platform;
    private final Logger logger;
    private final long startedAt = System.currentTimeMillis();
    public final ChatLog chat = new ChatLog();
    private BridgeServer bridge;
    private long lastSave;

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
        hello.addProperty("software", switch (platform) {
            case "neoforge" -> "NeoForge";
            default -> platform.substring(0, 1).toUpperCase(Locale.ROOT) + platform.substring(1);
        });
        hello.addProperty("software_version", server.getServerVersion());
        hello.addProperty("minecraft_version", server.getServerVersion());
        JsonArray caps = new JsonArray();
        for (String c : new String[] {"players", "actions", "chat", "private_chat", "save", "load", "update", "surface", "registry"}) caps.add(c);
        hello.add("capabilities", caps);
        // the server folder (where the panel connects)
        Path root = Path.of("").toAbsolutePath();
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
        chat.add("player", player.getUUID(), player.getGameProfile().name(), message);
    }

    // ---------------------------------------------------------------- dispatch

    /** Runs on the server thread and waits for the result. */
    private <T> T sync(Supplier<T> task) throws Exception {
        if (server.isSameThread()) return task.get();
        return server.submit(task).get(10, TimeUnit.SECONDS);
    }

    private JsonElement handle(String type, JsonObject req) throws Exception {
        return switch (type) {
            case "ping" -> new JsonObject();
            case "info" -> sync(this::info);
            case "players" -> sync(this::players);
            case "player.save" -> sync(() -> save(req));
            case "player.load" -> sync(() -> load(req));
            case "player.update" -> sync(() -> update(req));
            case "player.action" -> sync(() -> action(req));
            case "chat.history" -> chat.since(req.has("since") ? req.get("since").getAsLong() : 0);
            case "chat.send" -> sync(() -> chatSend(req));
            case "chat.private" -> sync(() -> chatPrivate(req));
            // off the server thread: offline users load from LuckPerms' storage
            case "luckperms.lookup" -> dev.xcrafttm.mcmanager.common.LuckPermsLookup.lookup(req.getAsJsonArray("uuids"), getClass().getClassLoader());
            case "world.surface" -> sync(() -> surface(req));
            case "registry.enchantments" -> sync(this::enchantments);
            // live inventories and the full player view come from the player file (saved first)
            default -> throw new IllegalArgumentException("not supported by the helper mod: " + type);
        };
    }

    // ---------------------------------------------------------------- info

    private static String dimension(ServerLevel level) {
        return level.dimension().identifier().toString();
    }

    private JsonObject serverInfo() {
        JsonObject s = new JsonObject();
        s.addProperty("name", platform);
        s.addProperty("version", server.getServerVersion());
        s.addProperty("minecraft_version", server.getServerVersion());
        s.addProperty("max_players", server.getMaxPlayers());
        s.addProperty("online_players", server.getPlayerCount());
        s.addProperty("motd", server.getMotd());
        s.addProperty("uptime_ms", System.currentTimeMillis() - startedAt);
        double mspt = server.getAverageTickTimeNanos() / 1_000_000.0;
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
            j.addProperty("name", dimension(level));
            j.addProperty("dimension", dimension(level));
            j.addProperty("players", level.players().size());
            j.addProperty("storm", level.isRaining());
            j.addProperty("thunder", level.isThundering());
            BlockPos spawn = level.getRespawnData().pos();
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
            border.addProperty("damage_per_block", b.getDamagePerBlock());
            border.addProperty("safe_zone", b.getSafeZone());
            border.addProperty("warning_blocks", b.getWarningBlocks());
            border.addProperty("warning_time", b.getWarningTime());
            j.add("border", border);
            worlds.add(j);
        }
        o.add("worlds", worlds);
        return o;
    }

    private JsonObject summary(ServerPlayer p) {
        JsonObject o = new JsonObject();
        o.addProperty("uuid", p.getUUID().toString());
        o.addProperty("name", p.getGameProfile().name());
        o.addProperty("display_name", p.getDisplayName().getString());
        ServerLevel level = p.level();
        o.addProperty("world", dimension(level));
        o.addProperty("dimension", dimension(level));
        JsonArray pos = new JsonArray();
        pos.add(p.getX());
        pos.add(p.getY());
        pos.add(p.getZ());
        o.add("pos", pos);
        o.addProperty("yaw", p.getYRot());
        o.addProperty("pitch", p.getXRot());
        o.addProperty("gamemode", p.gameMode.getGameModeForPlayer().getName());
        o.addProperty("health", p.getHealth());
        o.addProperty("max_health", p.getMaxHealth());
        o.addProperty("food", p.getFoodData().getFoodLevel());
        o.addProperty("xp_level", p.experienceLevel);
        NameAndId id = new NameAndId(p.getGameProfile());
        PlayerList list = server.getPlayerList();
        o.addProperty("op", list.isOp(id));
        o.addProperty("whitelisted", list.getWhiteList().isWhiteListed(id));
        o.addProperty("ping", p.connection.latency());
        return o;
    }

    private JsonObject players() {
        JsonObject o = new JsonObject();
        JsonArray list = new JsonArray();
        for (ServerPlayer p : server.getPlayerList().getPlayers()) list.add(summary(p));
        o.add("players", list);
        o.add("server", serverInfo());
        return o;
    }

    private ServerPlayer player(JsonObject req) {
        ServerPlayer p = server.getPlayerList().getPlayer(UUID.fromString(req.get("uuid").getAsString()));
        if (p == null) throw new IllegalStateException("player is not online");
        return p;
    }

    // ---------------------------------------------------------------- save / load / update

    private static Method saveMethod;

    /** PlayerList#save is protected: the same as when the server saves players. */
    private void savePlayer(ServerPlayer p) {
        try {
            if (saveMethod == null) {
                saveMethod = PlayerList.class.getDeclaredMethod("save", ServerPlayer.class);
                saveMethod.setAccessible(true);
            }
            saveMethod.invoke(server.getPlayerList(), p);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException("could not save the player: " + e);
        }
    }

    private JsonElement save(JsonObject req) {
        ServerPlayer p = server.getPlayerList().getPlayer(UUID.fromString(req.get("uuid").getAsString()));
        if (p == null) return new JsonObject();
        boolean force = req.has("force") && req.get("force").getAsBoolean();
        // reads save at most every 2 s; edits (force) always save
        if (!force && System.currentTimeMillis() - lastSave < 2000) return new JsonObject();
        lastSave = System.currentTimeMillis();
        savePlayer(p);
        return new JsonObject();
    }

    /** Applies the player file to the online player (after the panel edited it) and sends the client what changed. */
    private JsonElement load(JsonObject req) {
        ServerPlayer p = player(req);
        Optional<net.minecraft.nbt.CompoundTag> tag = server.getPlayerList().loadPlayerData(new NameAndId(p.getGameProfile()));
        if (tag.isEmpty()) throw new IllegalStateException("the player has no saved data");
        p.load(TagValueInput.create(ProblemReporter.DISCARDING, server.registryAccess(), tag.get()));
        p.connection.teleport(p.getX(), p.getY(), p.getZ(), p.getYRot(), p.getXRot());
        server.getPlayerList().sendAllPlayerInfo(p);
        server.getPlayerList().sendActivePlayerEffects(p);
        p.onUpdateAbilities();
        p.inventoryMenu.sendAllDataToRemote();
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
        if (has(patch, "health")) p.setHealth((float) Math.max(0, Math.min(p.getMaxHealth(), patch.get("health").getAsDouble())));
        if (has(patch, "food")) p.getFoodData().setFoodLevel(patch.get("food").getAsInt());
        if (has(patch, "saturation")) p.getFoodData().setSaturation(patch.get("saturation").getAsFloat());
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
            p.getAbilities().mayfly = patch.get("may_fly").getAsBoolean();
            if (!p.getAbilities().mayfly) p.getAbilities().flying = false;
            abilities = true;
        }
        if (has(patch, "flying")) {
            boolean fly = patch.get("flying").getAsBoolean();
            if (fly) p.getAbilities().mayfly = true;
            p.getAbilities().flying = fly;
            abilities = true;
        }
        if (has(patch, "invulnerable")) {
            p.getAbilities().invulnerable = patch.get("invulnerable").getAsBoolean();
            abilities = true;
        }
        if (has(patch, "walk_speed")) {
            p.getAbilities().setWalkingSpeed(patch.get("walk_speed").getAsFloat());
            abilities = true;
        }
        if (has(patch, "fly_speed")) {
            p.getAbilities().setFlyingSpeed(patch.get("fly_speed").getAsFloat());
            abilities = true;
        }
        if (abilities) p.onUpdateAbilities();
        if (has(patch, "effects")) {
            p.removeAllEffects();
            var registry = server.registryAccess().lookupOrThrow(Registries.MOB_EFFECT);
            for (JsonElement el : patch.getAsJsonArray("effects")) {
                JsonObject e = el.getAsJsonObject();
                ResourceKey<MobEffect> key = ResourceKey.create(Registries.MOB_EFFECT, net.minecraft.resources.Identifier.parse(e.get("id").getAsString()));
                Holder<MobEffect> effect = registry.get(key).orElseThrow(() -> new IllegalArgumentException("unknown effect " + e.get("id").getAsString()));
                int duration = has(e, "duration") ? e.get("duration").getAsInt() : 600;
                int amplifier = has(e, "amplifier") ? e.get("amplifier").getAsInt() : 0;
                boolean ambient = has(e, "ambient") && e.get("ambient").getAsBoolean();
                boolean particles = !has(e, "show_particles") || e.get("show_particles").getAsBoolean();
                boolean icon = !has(e, "show_icon") || e.get("show_icon").getAsBoolean();
                p.addEffect(new MobEffectInstance(effect, duration, amplifier, ambient, particles, icon));
            }
        }
        if (has(patch, "location")) {
            JsonObject l = patch.getAsJsonObject("location");
            ServerLevel target = has(l, "dimension") ? level(l.get("dimension").getAsString()) : p.level();
            if (target == null) throw new IllegalArgumentException("unknown dimension");
            float yaw = has(l, "yaw") ? l.get("yaw").getAsFloat() : p.getYRot();
            p.teleportTo(target, l.get("x").getAsDouble(), l.get("y").getAsDouble(), l.get("z").getAsDouble(), Set.<Relative>of(), yaw, p.getXRot(), true);
        }
        if (has(patch, "selected_slot")) {
            // the inventory's selected slot follows the client; leave it to the file round trip
            throw new IllegalArgumentException("not supported by the helper mod: selected_slot");
        }
        return new JsonObject();
    }

    private ServerLevel level(String dimension) {
        for (ServerLevel l : server.getAllLevels()) if (dimension(l).equals(dimension)) return l;
        return null;
    }

    // ---------------------------------------------------------------- actions (the game's commands)

    private void command(String cmd) {
        server.getCommands().performPrefixedCommand(server.createCommandSourceStack(), cmd);
    }

    private static String quoted(String reason) {
        return reason == null ? "" : reason.replace('\n', ' ').replace('\r', ' ');
    }

    private JsonElement action(JsonObject req) {
        JsonObject a = req.getAsJsonObject("action");
        String kind = a.get("action").getAsString();
        String name = has(req, "name") ? req.get("name").getAsString() : null;
        ServerPlayer online = has(req, "uuid") ? server.getPlayerList().getPlayer(UUID.fromString(req.get("uuid").getAsString())) : null;
        if (online != null) name = online.getGameProfile().name();
        if (name == null || !name.matches("[A-Za-z0-9_]{1,16}")) throw new IllegalArgumentException("player has no valid name");
        String reason = has(a, "reason") ? a.get("reason").getAsString() : null;
        switch (kind) {
            case "kick" -> command("kick " + name + " " + quoted(reason));
            case "ban" -> command("ban " + name + " " + quoted(reason));
            case "unban" -> command("pardon " + name);
            case "ban_ip" -> command("ban-ip " + name + " " + quoted(reason));
            case "op" -> command("op " + name);
            case "deop" -> command("deop " + name);
            case "whitelist_add" -> command("whitelist add " + name);
            case "whitelist_remove" -> command("whitelist remove " + name);
            case "message" -> command("tellraw " + name + " " + a.get("message"));
            case "title" -> {
                if (has(a, "fade_in") || has(a, "stay") || has(a, "fade_out")) {
                    command("title " + name + " times " + (has(a, "fade_in") ? a.get("fade_in").getAsInt() : 10) + " "
                            + (has(a, "stay") ? a.get("stay").getAsInt() : 70) + " " + (has(a, "fade_out") ? a.get("fade_out").getAsInt() : 20));
                }
                if (has(a, "subtitle")) command("title " + name + " subtitle " + a.get("subtitle"));
                command("title " + name + " title " + a.get("title"));
            }
            case "kill" -> command("kill " + name);
            case "heal" -> {
                if (online == null) throw new IllegalStateException("player is not online");
                online.setHealth(online.getMaxHealth());
            }
            case "feed" -> {
                if (online == null) throw new IllegalStateException("player is not online");
                online.getFoodData().setFoodLevel(20);
                online.getFoodData().setSaturation(20f);
            }
            case "clear_effects" -> command("effect clear " + name);
            case "strike" -> command("execute at " + name + " run summon minecraft:lightning_bolt ~ ~ ~");
            case "teleport_to_player" -> {
                ServerPlayer target = server.getPlayerList().getPlayer(UUID.fromString(a.get("target").getAsString()));
                if (target == null) throw new IllegalStateException("the target is not online");
                command("tp " + name + " " + target.getGameProfile().name());
            }
            case "teleport_to_spawn" -> {
                if (online == null) throw new IllegalStateException("player is not online");
                ServerLevel overworld = server.overworld();
                BlockPos spawn = overworld.getRespawnData().pos();
                online.teleportTo(overworld, spawn.getX() + 0.5, spawn.getY(), spawn.getZ() + 0.5, Set.<Relative>of(), online.getYRot(), online.getXRot(), true);
            }
            default -> throw new IllegalArgumentException("not supported by the helper mod: " + kind);
        }
        return new JsonObject();
    }

    // ---------------------------------------------------------------- chat

    private JsonElement chatSend(JsonObject req) {
        String name = req.get("name").getAsString();
        String message = req.get("message").getAsString();
        if (message.isBlank() || message.length() > 256 || name.length() > 64) throw new IllegalArgumentException("invalid message");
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
        JsonObject body;
        if (req.has("component") && req.get("component").isJsonObject()) {
            body = req.get("component").getAsJsonObject().deepCopy();
        } else {
            body = new JsonObject();
            body.addProperty("text", message);
        }
        if (!body.has("color")) body.addProperty("color", "white");
        text.add(body);
        Component line = ComponentSerialization.CODEC
                .parse(RegistryOps.create(JsonOps.INSTANCE, server.registryAccess()), text)
                .getOrThrow(IllegalArgumentException::new);
        server.getPlayerList().broadcastSystemMessage(line, false);
        logger.info("[Panel] <" + name + "> " + message);
        chat.add("panel", null, name, message, req.has("component") && req.get("component").isJsonObject() ? req.get("component") : null);
        return new JsonObject();
    }

    private Component component(JsonElement json) {
        return ComponentSerialization.CODEC
                .parse(RegistryOps.create(JsonOps.INSTANCE, server.registryAccess()), json)
                .getOrThrow(IllegalArgumentException::new);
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
        if (message.isBlank() || message.length() > 256 || name.length() > 64) throw new IllegalArgumentException("invalid message");
        ServerPlayer p = server.getPlayerList().getPlayer(uuid);
        if (p == null) throw new IllegalStateException("player is not online");
        JsonElement given = req.has("component") && req.get("component").isJsonObject() ? req.get("component") : null;
        JsonObject body = given != null ? given.getAsJsonObject().deepCopy() : text(message, "white");
        if (!body.has("color")) body.addProperty("color", "white");
        JsonObject reply = text(" [Reply]", "aqua");
        JsonObject click = new JsonObject();
        click.addProperty("action", "suggest_command");
        click.addProperty("command", "/panelreply ");
        reply.add("click_event", click);
        JsonObject hover = new JsonObject();
        hover.addProperty("action", "show_text");
        hover.addProperty("value", "Reply to " + name);
        reply.add("hover_event", hover);
        JsonArray line = new JsonArray();
        line.add("");
        line.add(text("[Panel] ", "aqua"));
        line.add(text(name + " → you: ", "gray"));
        line.add(body);
        line.add(reply);
        p.sendSystemMessage(component(line));
        logger.info("[Panel] " + name + " -> " + p.getGameProfile().name() + ": " + message);
        chat.add("private_out", null, name, message, given, uuid, p.getGameProfile().name());
        return new JsonObject();
    }

    private final java.util.Map<UUID, Long> lastReply = new java.util.concurrent.ConcurrentHashMap<>();

    /** /panelreply <message>: a player answering the panel. */
    private void reply(ServerPlayer p, String raw) {
        long now = System.currentTimeMillis();
        Long before = lastReply.put(p.getUUID(), now);
        if (before != null && now - before < 1500) {
            p.sendSystemMessage(component(text("Slow down a little.", "red")));
            return;
        }
        String message = raw.replaceAll("§.", "").replaceAll("\\p{Cntrl}", "").trim();
        if (message.isEmpty()) return;
        if (message.length() > 256) message = message.substring(0, 256);
        String name = p.getGameProfile().name();
        chat.add("private_in", p.getUUID(), name, message, null, null, null);
        logger.info(name + " -> [Panel]: " + message);
        JsonArray line = new JsonArray();
        line.add("");
        line.add(text("[Panel] ", "aqua"));
        line.add(text("you → panel: ", "gray"));
        line.add(text(message, "white"));
        p.sendSystemMessage(component(line));
    }

    /**
     * Registers /panelreply (and /preply) on a command dispatcher. Loaders call this whenever the
     * server builds its commands (start and /reload); the handler may not exist yet at that point.
     */
    public static void registerCommands(CommandDispatcher<CommandSourceStack> dispatcher, Supplier<ModHandler> handler) {
        var node = dispatcher.register(Commands.literal("panelreply")
                .then(Commands.argument("message", StringArgumentType.greedyString()).executes(c -> {
                    ModHandler h = handler.get();
                    ServerPlayer p = c.getSource().getPlayer();
                    if (h == null || p == null) return 0;
                    h.reply(p, StringArgumentType.getString(c, "message"));
                    return 1;
                })));
        dispatcher.register(Commands.literal("preply").redirect(node));
    }

    // ---------------------------------------------------------------- world, registries

    private JsonElement surface(JsonObject req) {
        ServerLevel l = has(req, "dimension") ? level(req.get("dimension").getAsString()) : server.overworld();
        if (l == null) throw new IllegalArgumentException("unknown dimension");
        int x = req.get("x").getAsInt(), z = req.get("z").getAsInt();
        JsonObject r = new JsonObject();
        if (l.getChunkSource().getChunkNow(x >> 4, z >> 4) == null && !l.hasChunk(x >> 4, z >> 4)) {
            r.add("y", com.google.gson.JsonNull.INSTANCE);
            return r;
        }
        r.addProperty("y", l.getHeight(Heightmap.Types.MOTION_BLOCKING_NO_LEAVES, x, z));
        return r;
    }

    private JsonElement enchantments() {
        JsonArray out = new JsonArray();
        var registry = server.registryAccess().lookupOrThrow(Registries.ENCHANTMENT);
        var ops = RegistryOps.create(JsonOps.INSTANCE, server.registryAccess());
        registry.listElements().forEach(holder -> {
            JsonObject o = new JsonObject();
            o.addProperty("id", holder.key().identifier().toString());
            var e = holder.value();
            o.addProperty("max_level", e.getMaxLevel());
            ComponentSerialization.CODEC.encodeStart(ops, e.description()).result().ifPresent(json -> o.add("name", json));
            out.add(o);
        });
        JsonObject r = new JsonObject();
        r.add("enchantments", out);
        return r;
    }
}
