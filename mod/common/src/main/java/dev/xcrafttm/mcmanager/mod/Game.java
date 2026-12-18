package dev.xcrafttm.mcmanager.mod;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.mojang.serialization.JsonOps;
import net.minecraft.SharedConstants;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.core.BlockPos;
//#if MC >= 1.20.5
import net.minecraft.core.Holder;
//#endif
//#if MC >= 1.19.3
import net.minecraft.core.registries.Registries;
//#endif
import net.minecraft.network.chat.Component;
//#if MC >= 1.20.3
import net.minecraft.network.chat.ComponentSerialization;
//#endif
//#if MC >= 1.17
import net.minecraft.network.protocol.game.ClientboundSetSubtitleTextPacket;
import net.minecraft.network.protocol.game.ClientboundSetTitleTextPacket;
import net.minecraft.network.protocol.game.ClientboundSetTitlesAnimationPacket;
//#else
import net.minecraft.network.protocol.game.ClientboundSetTitlesPacket;
//#endif
//#if MC >= 1.20.3
import net.minecraft.resources.RegistryOps;
//#endif
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
//#if MC >= 1.21.9
import net.minecraft.server.players.NameAndId;
//#else
import com.mojang.authlib.GameProfile;
//#endif
import net.minecraft.server.players.PlayerList;
import net.minecraft.server.players.UserBanListEntry;
import net.minecraft.server.players.UserWhiteListEntry;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
//#if MC >= 1.21.2
import net.minecraft.world.entity.EntitySpawnReason;
import net.minecraft.world.entity.Relative;
//#endif
//#if MC < 26.2
import net.minecraft.world.entity.EntityType;
//#endif
import net.minecraft.world.entity.LightningBolt;
import net.minecraft.world.level.border.WorldBorder;
//#if MC >= 1.21.9
import net.minecraft.world.level.storage.LevelData;
//#endif

import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.Collections;
import java.util.Date;
import java.util.Optional;
import java.util.UUID;

/**
 * Everything that differs between Minecraft versions, in one place. The `//#if MC ...` blocks are
 * resolved by the build (mod/preprocess.gradle), so each jar only contains its version's calls.
 */
final class Game {
    private Game() {
    }

    // ---------------------------------------------------------------- identity

    static int dataVersion() {
        //#if MC >= 1.21.6
        return SharedConstants.getCurrentVersion().dataVersion().version();
        //#elif MC >= 1.18
        return SharedConstants.getCurrentVersion().getDataVersion().getVersion();
        //#else
        return SharedConstants.getCurrentVersion().getWorldVersion();
        //#endif
    }

    static String name(ServerPlayer p) {
        //#if MC >= 1.21.9
        return p.getGameProfile().name();
        //#else
        return p.getGameProfile().getName();
        //#endif
    }

    static ServerLevel level(ServerPlayer p) {
        //#if MC >= 1.21.6
        return p.level();
        //#elif MC >= 1.20
        return p.serverLevel();
        //#else
        return p.getLevel();
        //#endif
    }

    static String dimension(ServerLevel level) {
        return key(level.dimension());
    }

    /** A registry key's id ("minecraft:overworld"). */
    static String key(ResourceKey<?> key) {
        //#if MC >= 1.21.11
        return key.identifier().toString();
        //#else
        return key.location().toString();
        //#endif
    }

    //#if MC >= 1.21.11
    static net.minecraft.resources.Identifier location(String id) {
        return net.minecraft.resources.Identifier.parse(id);
    }
    //#elif MC >= 1.21
    static net.minecraft.resources.ResourceLocation location(String id) {
        return net.minecraft.resources.ResourceLocation.parse(id);
    }
    //#else
    static net.minecraft.resources.ResourceLocation location(String id) {
        return new net.minecraft.resources.ResourceLocation(id);
    }
    //#endif

    static BlockPos spawn(ServerLevel level) {
        //#if MC >= 1.21.9
        return level.getRespawnData().pos();
        //#else
        return level.getSharedSpawnPos();
        //#endif
    }

    static ServerPlayer sourcePlayer(CommandSourceStack source) {
        //#if MC >= 1.19
        return source.getPlayer();
        //#else
        return source.getEntity() instanceof ServerPlayer ? (ServerPlayer) source.getEntity() : null;
        //#endif
    }

    static Component literal(String text) {
        //#if MC >= 1.19
        return Component.literal(text);
        //#else
        return new net.minecraft.network.chat.TextComponent(text);
        //#endif
    }

    static Component translatable(String key) {
        //#if MC >= 1.19
        return Component.translatable(key);
        //#else
        return new net.minecraft.network.chat.TranslatableComponent(key);
        //#endif
    }

    static void send(ServerPlayer p, Component message) {
        //#if MC >= 1.19
        p.sendSystemMessage(message);
        //#else
        p.sendMessage(message, net.minecraft.Util.NIL_UUID);
        //#endif
    }

    static void broadcast(MinecraftServer server, Component message) {
        //#if MC >= 1.19
        server.getPlayerList().broadcastSystemMessage(message, false);
        //#else
        server.getPlayerList().broadcastMessage(message, net.minecraft.network.chat.ChatType.SYSTEM, net.minecraft.Util.NIL_UUID);
        //#endif
    }

    static int latency(ServerPlayer p) {
        //#if MC >= 1.20.2
        return p.connection.latency();
        //#else
        return p.latency;
        //#endif
    }

    static double mspt(MinecraftServer server) {
        //#if MC >= 1.20.3
        return server.getAverageTickTimeNanos() / 1_000_000.0;
        //#else
        return server.getAverageTickTime();
        //#endif
    }

    // ---------------------------------------------------------------- profiles, ops, bans

    //#if MC >= 1.21.9
    private static NameAndId id(ServerPlayer p) {
        return new NameAndId(p.getGameProfile());
    }

    /** The profile of a player who may be offline (by uuid and the name the panel knows). */
    private static NameAndId id(MinecraftServer server, UUID uuid, String name) {
        ServerPlayer online = uuid != null ? server.getPlayerList().getPlayer(uuid) : null;
        if (online != null) return id(online);
        if (uuid != null) {
            Optional<NameAndId> known = server.services().nameToIdCache().get(uuid);
            if (known.isPresent()) return known.get();
        }
        // the uuid the panel sent is the player; a lookup by name can answer with somebody else
        // (a name that changed hands, an offline-mode uuid) and may ask Mojang on the server thread
        if (uuid != null && name != null) return new NameAndId(uuid, name);
        if (uuid == null && name != null) {
            Optional<NameAndId> known = server.services().nameToIdCache().get(name);
            if (known.isPresent()) return known.get();
        }
        throw new IllegalArgumentException("unknown player");
    }
    //#else
    private static GameProfile id(ServerPlayer p) {
        return p.getGameProfile();
    }

    /** The profile of a player who may be offline (by uuid and the name the panel knows). */
    private static GameProfile id(MinecraftServer server, UUID uuid, String name) {
        ServerPlayer online = uuid != null ? server.getPlayerList().getPlayer(uuid) : null;
        if (online != null) return id(online);
        // the uuid the panel sent is the player; a lookup by name can answer with somebody else
        // (a name that changed hands, an offline-mode uuid) and may ask Mojang on the server thread
        //#if MC >= 1.17
        if (uuid != null) {
            Optional<GameProfile> known = server.getProfileCache().get(uuid);
            if (known.isPresent()) return known.get();
        }
        if (uuid != null && name != null) return new GameProfile(uuid, name);
        if (uuid == null && name != null) {
            Optional<GameProfile> known = server.getProfileCache().get(name);
            if (known.isPresent()) return known.get();
        }
        //#else
        GameProfile known = uuid != null ? server.getProfileCache().get(uuid) : null;
        if (known != null) return known;
        if (uuid != null && name != null) return new GameProfile(uuid, name);
        if (uuid == null && name != null) known = server.getProfileCache().get(name);
        if (known != null) return known;
        //#endif
        throw new IllegalArgumentException("unknown player");
    }
    //#endif

    static boolean isOp(MinecraftServer server, ServerPlayer p) {
        return server.getPlayerList().isOp(id(p));
    }

    static boolean isWhitelisted(MinecraftServer server, ServerPlayer p) {
        return server.getPlayerList().getWhiteList().isWhiteListed(id(p));
    }

    static void ban(MinecraftServer server, UUID uuid, String name, String reason, Date expires) {
        server.getPlayerList().getBans().add(new UserBanListEntry(id(server, uuid, name), null, "Panel", expires, reason));
    }

    static void unban(MinecraftServer server, UUID uuid, String name) {
        server.getPlayerList().getBans().remove(id(server, uuid, name));
    }

    static void permission(MinecraftServer server, String action, UUID uuid, String name) {
        PlayerList list = server.getPlayerList();
        switch (action) {
            case "op":
                list.op(id(server, uuid, name));
                break;
            case "deop":
                list.deop(id(server, uuid, name));
                break;
            case "whitelist_add":
                list.getWhiteList().add(new UserWhiteListEntry(id(server, uuid, name)));
                break;
            default:
                list.getWhiteList().remove(id(server, uuid, name));
        }
    }

    static void setWhitelist(MinecraftServer server, boolean on) {
        //#if MC >= 1.21.9
        server.setUsingWhitelist(on);
        //#else
        server.getPlayerList().setUsingWhiteList(on);
        //#endif
    }

    static boolean setSimulationDistance(MinecraftServer server, int distance) {
        //#if MC >= 1.18
        server.getPlayerList().setSimulationDistance(distance);
        return true;
        //#else
        return false;
        //#endif
    }

    /** PvP became a game rule in 1.21.9. */
    static boolean setPvp(MinecraftServer server, boolean on) {
        //#if MC >= 1.21.9
        return false;
        //#else
        server.setPvpAllowed(on);
        return true;
        //#endif
    }

    // ---------------------------------------------------------------- player data

    private static Method saveMethod;

    /**
     * PlayerList#save (protected): what the server does when it saves a player. Found by its
     * shape, since older versions run with obfuscated names; saving everyone is the fallback.
     */
    static void savePlayer(MinecraftServer server, ServerPlayer p) {
        PlayerList list = server.getPlayerList();
        try {
            if (saveMethod == null) {
                for (Method m : PlayerList.class.getDeclaredMethods()) {
                    Class<?>[] params = m.getParameterTypes();
                    if (Modifier.isProtected(m.getModifiers()) && !Modifier.isStatic(m.getModifiers()) && m.getReturnType() == void.class
                            && params.length == 1 && params[0] == ServerPlayer.class) {
                        m.setAccessible(true);
                        saveMethod = m;
                        break;
                    }
                }
            }
            if (saveMethod != null) {
                saveMethod.invoke(list, p);
                return;
            }
        } catch (ReflectiveOperationException | RuntimeException ignored) {
        }
        list.saveAll();
    }

    /** Reads the player's file and applies it to the online player. */
    static void loadPlayer(MinecraftServer server, ServerPlayer p) {
        //#if MC >= 1.21.9
        Optional<net.minecraft.nbt.CompoundTag> tag = server.getPlayerList().loadPlayerData(id(p));
        if (!tag.isPresent()) throw new IllegalStateException("the player has no saved data");
        p.load(net.minecraft.world.level.storage.TagValueInput.create(net.minecraft.util.ProblemReporter.DISCARDING, server.registryAccess(), tag.get()));
        //#elif MC >= 1.21.6
        if (!server.getPlayerList().load(p, net.minecraft.util.ProblemReporter.DISCARDING).isPresent()) throw new IllegalStateException("the player has no saved data");
        //#elif MC >= 1.20.5
        if (!server.getPlayerList().load(p).isPresent()) throw new IllegalStateException("the player has no saved data");
        //#else
        if (server.getPlayerList().load(p) == null) throw new IllegalStateException("the player has no saved data");
        //#endif
    }

    static void sendEffects(MinecraftServer server, ServerPlayer p) {
        //#if MC >= 1.21
        server.getPlayerList().sendActivePlayerEffects(p);
        //#else
        for (MobEffectInstance e : p.getActiveEffects()) {
            //#if MC >= 1.20.5
            p.connection.send(new net.minecraft.network.protocol.game.ClientboundUpdateMobEffectPacket(p.getId(), e, false));
            //#else
            p.connection.send(new net.minecraft.network.protocol.game.ClientboundUpdateMobEffectPacket(p.getId(), e));
            //#endif
        }
        //#endif
    }

    static void teleport(ServerPlayer p, ServerLevel level, double x, double y, double z, float yaw, float pitch) {
        //#if MC >= 1.21.2
        p.teleportTo(level, x, y, z, Collections.<Relative>emptySet(), yaw, pitch, true);
        //#else
        p.teleportTo(level, x, y, z, yaw, pitch);
        //#endif
    }

    static MobEffectInstance effect(MinecraftServer server, String id, int duration, int amplifier, boolean ambient, boolean particles, boolean icon) {
        //#if MC >= 1.20.5
        ResourceKey<MobEffect> key = ResourceKey.create(Registries.MOB_EFFECT, location(id));
        Optional<Holder.Reference<MobEffect>> effect = server.registryAccess().lookupOrThrow(Registries.MOB_EFFECT).get(key);
        return effect.map(h -> new MobEffectInstance(h, duration, amplifier, ambient, particles, icon)).orElse(null);
        //#elif MC >= 1.19.3
        Optional<MobEffect> effect = net.minecraft.core.registries.BuiltInRegistries.MOB_EFFECT.getOptional(location(id));
        return effect.map(e -> new MobEffectInstance(e, duration, amplifier, ambient, particles, icon)).orElse(null);
        //#else
        Optional<MobEffect> effect = net.minecraft.core.Registry.MOB_EFFECT.getOptional(location(id));
        return effect.map(e -> new MobEffectInstance(e, duration, amplifier, ambient, particles, icon)).orElse(null);
        //#endif
    }

    static void kill(ServerPlayer p) {
        //#if MC >= 1.21.2
        p.kill(level(p));
        //#else
        p.kill();
        //#endif
    }

    static void strike(ServerPlayer p) {
        ServerLevel level = level(p);
        //#if MC >= 26.2
        LightningBolt bolt = net.minecraft.world.entity.EntityTypes.LIGHTNING_BOLT.create(level, EntitySpawnReason.COMMAND);
        //#elif MC >= 1.21.2
        LightningBolt bolt = EntityType.LIGHTNING_BOLT.create(level, EntitySpawnReason.COMMAND);
        //#else
        LightningBolt bolt = EntityType.LIGHTNING_BOLT.create(level);
        //#endif
        if (bolt == null) return;
        //#if MC >= 1.21.5
        bolt.snapTo(p.position());
        //#else
        bolt.moveTo(p.position());
        //#endif
        level.addFreshEntity(bolt);
    }

    // ---------------------------------------------------------------- text

    static Component component(MinecraftServer server, JsonElement json) {
        //#if MC >= 1.20.3
        com.mojang.serialization.DataResult<Component> r = ComponentSerialization.CODEC.parse(RegistryOps.create(JsonOps.INSTANCE, server.registryAccess()), json);
        return r.result().orElseThrow(() -> new IllegalArgumentException(r.error().map(e -> e.message()).orElse("invalid text")));
        //#else
        Component c = Component.Serializer.fromJson(json);
        if (c == null) throw new IllegalArgumentException("invalid text");
        return c;
        //#endif
    }

    /** " [Reply]" with a click that suggests /panelreply (the event keys changed in 1.21.5). */
    static JsonObject replyButton(String to) {
        JsonObject reply = new JsonObject();
        reply.addProperty("text", " [Reply]");
        reply.addProperty("color", "aqua");
        JsonObject click = new JsonObject();
        click.addProperty("action", "suggest_command");
        JsonObject hover = new JsonObject();
        hover.addProperty("action", "show_text");
        //#if MC >= 1.21.5
        click.addProperty("command", "/panelreply ");
        reply.add("click_event", click);
        hover.addProperty("value", "Reply to " + to);
        reply.add("hover_event", hover);
        //#else
        click.addProperty("value", "/panelreply ");
        reply.add("clickEvent", click);
        hover.addProperty("contents", "Reply to " + to);
        reply.add("hoverEvent", hover);
        //#endif
        return reply;
    }

    static void actionBar(ServerPlayer p, Component message) {
        //#if MC >= 1.17
        p.connection.send(new net.minecraft.network.protocol.game.ClientboundSetActionBarTextPacket(message));
        //#else
        p.displayClientMessage(message, true);
        //#endif
    }

    static void title(ServerPlayer p, Component title, Component subtitle, int in, int stay, int out) {
        //#if MC >= 1.17
        p.connection.send(new ClientboundSetTitlesAnimationPacket(in, stay, out));
        if (subtitle != null) p.connection.send(new ClientboundSetSubtitleTextPacket(subtitle));
        p.connection.send(new ClientboundSetTitleTextPacket(title));
        //#else
        p.connection.send(new ClientboundSetTitlesPacket(in, stay, out));
        if (subtitle != null) p.connection.send(new ClientboundSetTitlesPacket(ClientboundSetTitlesPacket.Type.SUBTITLE, subtitle));
        p.connection.send(new ClientboundSetTitlesPacket(ClientboundSetTitlesPacket.Type.TITLE, title));
        //#endif
    }

    static void setSaturation(ServerPlayer p, float value) {
        //#if MC >= 1.17
        p.getFoodData().setSaturation(value);
        //#else
        // 1.16 servers have no setter: through the food data's save format
        net.minecraft.nbt.CompoundTag tag = new net.minecraft.nbt.CompoundTag();
        p.getFoodData().addAdditionalSaveData(tag);
        tag.putFloat("foodSaturationLevel", value);
        p.getFoodData().readAdditionalSaveData(tag);
        //#endif
    }

    /** Walk or fly speed (`walkSpeed`/`flySpeed`); 1.16 servers have no setters, so through the save format. */
    static void setSpeed(ServerPlayer p, boolean flying, float value) {
        //#if MC >= 1.17
        if (flying) abilities(p).setFlyingSpeed(value);
        else abilities(p).setWalkingSpeed(value);
        //#else
        net.minecraft.nbt.CompoundTag tag = new net.minecraft.nbt.CompoundTag();
        abilities(p).addSaveData(tag);
        tag.getCompound("abilities").putFloat(flying ? "flySpeed" : "walkSpeed", value);
        abilities(p).loadSaveData(tag);
        //#endif
    }

    static float yaw(ServerPlayer p) {
        //#if MC >= 1.17
        return p.getYRot();
        //#else
        return p.yRot;
        //#endif
    }

    static float pitch(ServerPlayer p) {
        //#if MC >= 1.17
        return p.getXRot();
        //#else
        return p.xRot;
        //#endif
    }

    static net.minecraft.world.entity.player.Abilities abilities(ServerPlayer p) {
        //#if MC >= 1.17
        return p.getAbilities();
        //#else
        return p.abilities;
        //#endif
    }

    /** Sends the client its whole inventory again. */
    static void syncInventory(ServerPlayer p) {
        //#if MC >= 1.17
        p.inventoryMenu.sendAllDataToRemote();
        //#else
        p.refreshContainer(p.inventoryMenu, p.inventoryMenu.getItems());
        //#endif
    }

    // ---------------------------------------------------------------- worlds

    /** The lowest block of a level (0 before the 1.17 height change). */
    static int minY(ServerLevel level) {
        //#if MC >= 1.21.2
        return level.getMinY();
        //#elif MC >= 1.17
        return level.getMinBuildHeight();
        //#else
        return 0;
        //#endif
    }

    static boolean isAir(ServerLevel level, BlockPos pos) {
        return level.getBlockState(pos).isAir();
    }

    static boolean isSolid(ServerLevel level, BlockPos pos) {
        //#if MC >= 1.20
        return level.getBlockState(pos).isSolid();
        //#else
        return level.getBlockState(pos).getMaterial().isSolid();
        //#endif
    }

    static double borderDamage(WorldBorder b) {
        return b.getDamagePerBlock();
    }

    static double borderSafeZone(WorldBorder b) {
        //#if MC >= 1.21.9
        return b.getSafeZone();
        //#else
        return b.getDamageSafeZone();
        //#endif
    }

    static int borderWarningBlocks(WorldBorder b) {
        return b.getWarningBlocks();
    }

    static int borderWarningTime(WorldBorder b) {
        return b.getWarningTime();
    }

    static void setBorderDamage(WorldBorder b, double v) {
        b.setDamagePerBlock(v);
    }

    static void setBorderSafeZone(WorldBorder b, double v) {
        //#if MC >= 1.21.9
        b.setSafeZone(v);
        //#else
        b.setDamageSafeZone(v);
        //#endif
    }

    static void setBorderWarningBlocks(WorldBorder b, int v) {
        b.setWarningBlocks(v);
    }

    static void setBorderWarningTime(WorldBorder b, int v) {
        b.setWarningTime(v);
    }

    static void borderLerp(ServerLevel level, WorldBorder b, double size, long seconds) {
        //#if MC >= 1.21.11
        // ticks from the level's game time
        b.lerpSizeBetween(b.getSize(), size, seconds * 20, level.getGameTime());
        //#else
        b.lerpSizeBetween(b.getSize(), size, seconds * 1000);
        //#endif
    }

    static void setSpawn(ServerLevel level, BlockPos pos) {
        //#if MC >= 1.21.9
        level.setRespawnData(LevelData.RespawnData.of(level.dimension(), pos, 0f, 0f));
        //#else
        level.setDefaultSpawnPos(pos, 0f);
        //#endif
    }

    //#if MC >= 26
    /** The game's own command where 26.x has no plain setter (time and weather run on world clocks and saved data). */
    private static void run(MinecraftServer server, ServerLevel level, String command) {
        server.getCommands().performPrefixedCommand(server.createCommandSourceStack().withLevel(level).withSuppressedOutput(), command);
    }

    static void setTime(MinecraftServer server, ServerLevel level, long ticks) {
        run(server, level, "time set " + ticks);
    }

    static void setWeather(MinecraftServer server, ServerLevel level, String weather, int ticks) {
        run(server, level, "weather " + weather + " " + ticks + "t");
    }
    //#else
    static void setTime(MinecraftServer server, ServerLevel level, long ticks) {
        // like /time set: every level shares the overworld's time
        for (ServerLevel l : server.getAllLevels()) l.setDayTime(ticks);
    }

    static void setWeather(MinecraftServer server, ServerLevel level, String weather, int ticks) {
        switch (weather) {
            case "clear":
                level.setWeatherParameters(ticks, 0, false, false);
                break;
            case "rain":
                level.setWeatherParameters(0, ticks, true, false);
                break;
            default:
                level.setWeatherParameters(0, ticks, true, true);
        }
    }
    //#endif

    //#if MC >= 1.21.11
    /** Typed game rules (a registry since 1.21.11). */
    static boolean setGameRule(MinecraftServer server, String name, String value) {
        net.minecraft.world.level.gamerules.GameRule<?> rule = net.minecraft.core.registries.BuiltInRegistries.GAME_RULE
                .getValue(net.minecraft.resources.Identifier.withDefaultNamespace(name));
        return rule != null && setRule(server, rule, value);
    }

    private static <T> boolean setRule(MinecraftServer server, net.minecraft.world.level.gamerules.GameRule<T> rule, String value) {
        Optional<T> parsed = rule.deserialize(value).result();
        if (!parsed.isPresent()) return false;
        server.overworld().getGameRules().set(rule, parsed.get(), server);
        return true;
    }
    //#else
    /** Game rules by their keys (camelCase names until 1.21.11). */
    static boolean setGameRule(MinecraftServer server, String name, String value) {
        net.minecraft.world.level.GameRules rules = server.getGameRules();
        final boolean[] done = {false};
        net.minecraft.world.level.GameRules.GameRuleTypeVisitor visitor = new net.minecraft.world.level.GameRules.GameRuleTypeVisitor() {
            @Override
            public <T extends net.minecraft.world.level.GameRules.Value<T>> void visit(net.minecraft.world.level.GameRules.Key<T> key, net.minecraft.world.level.GameRules.Type<T> type) {
                if (!key.getId().equals(name)) return;
                T rule = rules.getRule(key);
                if (rule instanceof net.minecraft.world.level.GameRules.BooleanValue) {
                    ((net.minecraft.world.level.GameRules.BooleanValue) rule).set(Boolean.parseBoolean(value), server);
                    done[0] = true;
                } else if (rule instanceof net.minecraft.world.level.GameRules.IntegerValue) {
                    //#if MC >= 1.17
                    ((net.minecraft.world.level.GameRules.IntegerValue) rule).set(Integer.parseInt(value), server);
                    //#else
                    // 1.16 has no setter for number rules: the game's own command
                    server.getCommands().performCommand(server.createCommandSourceStack().withSuppressedOutput(), "gamerule " + name + " " + Integer.parseInt(value));
                    //#endif
                    done[0] = true;
                }
            }
        };
        //#if MC >= 1.21.2
        rules.visitGameRuleTypes(visitor);
        //#else
        net.minecraft.world.level.GameRules.visitGameRuleTypes(visitor);
        //#endif
        return done[0];
    }
    //#endif

    // ---------------------------------------------------------------- registries

    static JsonObject enchantments(MinecraftServer server) {
        JsonArray out = new JsonArray();
        //#if MC >= 1.20.3
        RegistryOps<JsonElement> ops = RegistryOps.create(JsonOps.INSTANCE, server.registryAccess());
        //#endif
        //#if MC >= 1.21
        // data-driven since 1.21 (datapacks add their own)
        server.registryAccess().lookupOrThrow(Registries.ENCHANTMENT).listElements().forEach(holder -> {
            JsonObject o = new JsonObject();
            o.addProperty("id", key(holder.key()));
            o.addProperty("max_level", holder.value().getMaxLevel());
            ComponentSerialization.CODEC.encodeStart(ops, holder.value().description()).result().ifPresent(json -> o.add("name", json));
            out.add(o);
        });
        //#else
        //#if MC >= 1.19.3
        net.minecraft.core.Registry<net.minecraft.world.item.enchantment.Enchantment> registry = net.minecraft.core.registries.BuiltInRegistries.ENCHANTMENT;
        //#else
        net.minecraft.core.Registry<net.minecraft.world.item.enchantment.Enchantment> registry = net.minecraft.core.Registry.ENCHANTMENT;
        //#endif
        for (net.minecraft.world.item.enchantment.Enchantment e : registry) {
            JsonObject o = new JsonObject();
            o.addProperty("id", String.valueOf(registry.getKey(e)));
            o.addProperty("max_level", e.getMaxLevel());
            //#if MC >= 1.20.3
            ComponentSerialization.CODEC.encodeStart(ops, translatable(e.getDescriptionId())).result().ifPresent(json -> o.add("name", json));
            //#else
            o.add("name", Component.Serializer.toJsonTree(translatable(e.getDescriptionId())));
            //#endif
            out.add(o);
        }
        //#endif
        JsonObject r = new JsonObject();
        r.add("enchantments", out);
        return r;
    }

    // ---------------------------------------------------------------- inventory

    static net.minecraft.world.item.ItemStack itemFromNbt(MinecraftServer server, byte[] gzippedNbt) throws Exception {
        java.io.ByteArrayInputStream in = new java.io.ByteArrayInputStream(gzippedNbt);
        //#if MC >= 1.20.3
        net.minecraft.nbt.CompoundTag tag = net.minecraft.nbt.NbtIo.readCompressed(in, net.minecraft.nbt.NbtAccounter.create(2 * 1024 * 1024L));
        //#else
        net.minecraft.nbt.CompoundTag tag = net.minecraft.nbt.NbtIo.readCompressed(in);
        //#endif
        //#if MC >= 1.20.5
        RegistryOps<net.minecraft.nbt.Tag> ops = RegistryOps.create(net.minecraft.nbt.NbtOps.INSTANCE, server.registryAccess());
        return net.minecraft.world.item.ItemStack.CODEC.parse(ops, tag).result()
                .orElseThrow(() -> new IllegalArgumentException("invalid item NBT"));
        //#else
        return net.minecraft.world.item.ItemStack.of(tag);
        //#endif
    }

    static net.minecraft.world.item.ItemStack getSlot(ServerPlayer p, String slot) {
        if (slot.startsWith("inv:")) {
            int i = parseSlotIndex(slot, 4, 36);
            //#if MC >= 1.17
            return p.getInventory().getItem(i);
            //#else
            return p.inventory.getItem(i);
            //#endif
        }
        if (slot.startsWith("ender:")) {
            int i = parseSlotIndex(slot, 6, 27);
            return p.getEnderChestInventory().getItem(i);
        }
        return p.getItemBySlot(equipmentSlot(slot));
    }

    static void setSlot(ServerPlayer p, String slot, net.minecraft.world.item.ItemStack stack) {
        net.minecraft.world.item.ItemStack s = stack == null ? net.minecraft.world.item.ItemStack.EMPTY : stack;
        if (slot.startsWith("inv:")) {
            int i = parseSlotIndex(slot, 4, 36);
            //#if MC >= 1.17
            p.getInventory().setItem(i, s);
            //#else
            p.inventory.setItem(i, s);
            //#endif
            return;
        }
        if (slot.startsWith("ender:")) {
            int i = parseSlotIndex(slot, 6, 27);
            p.getEnderChestInventory().setItem(i, s);
            return;
        }
        p.setItemSlot(equipmentSlot(slot), s);
    }

    static void validateSlot(String slot) {
        if (slot == null) throw new IllegalArgumentException("missing slot");
        if (slot.startsWith("inv:")) {
            parseSlotIndex(slot, 4, 36);
            return;
        }
        if (slot.startsWith("ender:")) {
            parseSlotIndex(slot, 6, 27);
            return;
        }
        equipmentSlot(slot);
    }

    private static int parseSlotIndex(String slot, int offset, int max) {
        int i;
        try {
            i = Integer.parseInt(slot.substring(offset));
        } catch (NumberFormatException e) {
            throw new IllegalArgumentException("invalid slot: " + slot);
        }
        if (i < 0 || i >= max) throw new IllegalArgumentException("invalid slot: " + slot);
        return i;
    }

    private static net.minecraft.world.entity.EquipmentSlot equipmentSlot(String slot) {
        switch (slot) {
            case "armor:feet":
                return net.minecraft.world.entity.EquipmentSlot.FEET;
            case "armor:legs":
                return net.minecraft.world.entity.EquipmentSlot.LEGS;
            case "armor:chest":
                return net.minecraft.world.entity.EquipmentSlot.CHEST;
            case "armor:head":
                return net.minecraft.world.entity.EquipmentSlot.HEAD;
            case "offhand":
                return net.minecraft.world.entity.EquipmentSlot.OFFHAND;
            default:
                throw new IllegalArgumentException("invalid slot: " + slot);
        }
    }

    static void broadcastInventory(ServerPlayer p) {
        p.inventoryMenu.broadcastChanges();
        if (p.containerMenu != null && p.containerMenu != p.inventoryMenu) {
            p.containerMenu.broadcastChanges();
        }
    }
}
