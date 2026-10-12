package dev.xcrafttm.mcmanager.velocity;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.inject.Inject;
import com.velocitypowered.api.event.Subscribe;
import com.velocitypowered.api.event.connection.DisconnectEvent;
import com.velocitypowered.api.event.connection.PostLoginEvent;
import com.velocitypowered.api.event.player.ServerConnectedEvent;
import com.velocitypowered.api.event.proxy.ProxyInitializeEvent;
import com.velocitypowered.api.event.proxy.ProxyShutdownEvent;
import com.velocitypowered.api.plugin.annotation.DataDirectory;
import com.velocitypowered.api.proxy.Player;
import com.velocitypowered.api.proxy.ProxyServer;
import com.velocitypowered.api.proxy.server.RegisteredServer;
import dev.xcrafttm.mcmanager.common.BridgeServer;
import dev.xcrafttm.mcmanager.common.History;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.serializer.gson.GsonComponentSerializer;
import net.kyori.adventure.title.Title;

import java.nio.file.Path;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.logging.Level;
import java.util.logging.Logger;

public final class McManagerVelocity {
    private final ProxyServer proxy;
    private final Path dataDirectory;
    private final Logger logger = Logger.getLogger("CalagopusMcManager");
    private final long startedAt = System.currentTimeMillis();
    private final Map<UUID, Long> joinedAt = new ConcurrentHashMap<>();
    private BridgeServer bridge;
    private History history;

    @Inject
    public McManagerVelocity(ProxyServer proxy, @DataDirectory Path dataDirectory) {
        this.proxy = proxy;
        this.dataDirectory = dataDirectory;
    }

    @Subscribe
    public void onInit(ProxyInitializeEvent e) {
        history = new History(dataDirectory, logger);
        JsonObject hello = new JsonObject();
        hello.addProperty("protocol", BridgeServer.PROTOCOL);
        hello.addProperty("plugin_version", proxy.getPluginManager().fromInstance(this).flatMap(c -> c.getDescription().getVersion()).orElse("?"));
        try {
            String sha = dev.xcrafttm.mcmanager.common.BridgeServer.sha256(java.nio.file.Path.of(McManagerVelocity.class.getProtectionDomain().getCodeSource().getLocation().toURI()));
            if (sha != null) hello.addProperty("jar_sha256", sha);
        } catch (Exception ignored) {
            // not running from a jar file
        }
        hello.addProperty("platform", "velocity");
        hello.addProperty("software", proxy.getVersion().getName());
        hello.addProperty("software_version", proxy.getVersion().getVersion());
        JsonArray caps = new JsonArray();
        for (String c : new String[] {"players", "actions", "history", "servers"}) caps.add(c);
        hello.add("capabilities", caps);
        // Velocity runs from the server root; plugins/<id>/ is the data directory
        Path root = Path.of("").toAbsolutePath();
        bridge = new BridgeServer(root, logger, hello, this::handle);
        try {
            bridge.start();
        } catch (Throwable ex) {
            logger.log(Level.SEVERE, "Could not open the panel bridge socket", ex);
        }
    }

    @Subscribe
    public void onShutdown(ProxyShutdownEvent e) {
        if (bridge != null) bridge.stop();
        if (history != null) history.close();
    }

    @Subscribe
    public void onLogin(PostLoginEvent e) {
        Player p = e.getPlayer();
        joinedAt.put(p.getUniqueId(), System.currentTimeMillis());
        JsonObject d = new JsonObject();
        d.addProperty("name", p.getUsername());
        d.addProperty("ip", p.getRemoteAddress().getAddress().getHostAddress());
        d.addProperty("protocol", p.getProtocolVersion().getProtocol());
        history.record(p.getUniqueId(), "join", d);
    }

    @Subscribe
    public void onDisconnect(DisconnectEvent e) {
        JsonObject d = new JsonObject();
        Long since = joinedAt.remove(e.getPlayer().getUniqueId());
        if (since != null) d.addProperty("session_ms", System.currentTimeMillis() - since);
        history.record(e.getPlayer().getUniqueId(), "quit", d);
    }

    @Subscribe
    public void onServer(ServerConnectedEvent e) {
        JsonObject d = new JsonObject();
        d.addProperty("server", e.getServer().getServerInfo().getName());
        e.getPreviousServer().ifPresent(s -> d.addProperty("from", s.getServerInfo().getName()));
        history.record(e.getPlayer().getUniqueId(), "server", d);
    }

    private JsonObject summary(Player p) {
        JsonObject o = new JsonObject();
        o.addProperty("uuid", p.getUniqueId().toString());
        o.addProperty("name", p.getUsername());
        o.addProperty("ping", p.getPing());
        o.addProperty("protocol", p.getProtocolVersion().getProtocol());
        o.addProperty("client_version", p.getProtocolVersion().getName());
        p.getClientBrand();
        if (p.getClientBrand() != null) o.addProperty("client_brand", p.getClientBrand());
        p.getCurrentServer().ifPresent(s -> o.addProperty("server", s.getServerInfo().getName()));
        p.getGameProfile().getProperties().stream()
                .filter(prop -> prop.getName().equals("textures"))
                .findFirst()
                .ifPresent(prop -> {
                    try {
                        String json = new String(java.util.Base64.getDecoder().decode(prop.getValue()), java.nio.charset.StandardCharsets.UTF_8);
                        JsonObject t = com.google.gson.JsonParser.parseString(json).getAsJsonObject();
                        o.addProperty("skin", t.getAsJsonObject("textures").getAsJsonObject("SKIN").get("url").getAsString());
                    } catch (Exception ignored) {
                    }
                });
        return o;
    }

    private JsonObject serverInfo() {
        JsonObject s = new JsonObject();
        s.addProperty("name", proxy.getVersion().getName());
        s.addProperty("version", proxy.getVersion().getVersion());
        s.addProperty("max_players", proxy.getConfiguration().getShowMaxPlayers());
        s.addProperty("online_players", proxy.getPlayerCount());
        s.addProperty("uptime_ms", System.currentTimeMillis() - startedAt);
        JsonArray servers = new JsonArray();
        for (RegisteredServer rs : proxy.getAllServers()) {
            JsonObject j = new JsonObject();
            j.addProperty("name", rs.getServerInfo().getName());
            j.addProperty("address", rs.getServerInfo().getAddress().toString());
            j.addProperty("players", rs.getPlayersConnected().size());
            servers.add(j);
        }
        s.add("servers", servers);
        return s;
    }

    private JsonElement handle(String type, JsonObject req) {
        switch (type) {
            case "ping":
                return new JsonObject();
            case "info": {
                JsonObject o = serverInfo();
                o.add("worlds", new JsonArray());
                return o;
            }
            case "players": {
                JsonObject o = new JsonObject();
                JsonArray list = new JsonArray();
                for (Player p : proxy.getAllPlayers()) list.add(summary(p));
                o.add("players", list);
                o.add("server", serverInfo());
                return o;
            }
            case "player": {
                Player p = player(req);
                JsonObject o = summary(p);
                o.addProperty("ip", p.getRemoteAddress().getAddress().getHostAddress());
                o.addProperty("locale", p.getEffectiveLocale() != null ? p.getEffectiveLocale().toString() : null);
                o.addProperty("proxy", true);
                return o;
            }
            case "player.save":
                return new JsonObject();
            case "player.action":
                return action(req);
            default:
                throw new IllegalArgumentException("not supported on a Velocity proxy: " + type);
        }
    }

    private Player player(JsonObject req) {
        UUID uuid = UUID.fromString(req.get("uuid").getAsString());
        return proxy.getPlayer(uuid).orElseThrow(() -> new IllegalStateException("player is not online"));
    }

    private JsonElement action(JsonObject req) {
        JsonObject a = req.getAsJsonObject("action");
        String action = a.get("action").getAsString();
        Player p = player(req);
        switch (action) {
            case "kick" -> p.disconnect(Component.text(a.has("reason") && !a.get("reason").isJsonNull() ? a.get("reason").getAsString() : "Kicked by an operator."));
            case "message" -> p.sendMessage(GsonComponentSerializer.gson().deserialize(a.get("message").toString()));
            case "title" -> {
                Component title = GsonComponentSerializer.gson().deserialize(a.get("title").toString());
                Component sub = a.has("subtitle") && !a.get("subtitle").isJsonNull() ? GsonComponentSerializer.gson().deserialize(a.get("subtitle").toString()) : Component.empty();
                p.showTitle(Title.title(title, sub));
            }
            case "send_to_server" -> {
                Optional<RegisteredServer> target = proxy.getServer(a.get("server").getAsString());
                if (target.isEmpty()) throw new IllegalArgumentException("unknown server");
                p.createConnectionRequest(target.get()).fireAndForget();
            }
            default -> throw new IllegalArgumentException("not supported on a Velocity proxy: " + action);
        }
        return new JsonObject();
    }
}
