package dev.xcrafttm.mcmanager.bungee;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import dev.xcrafttm.mcmanager.common.BridgeError;
import dev.xcrafttm.mcmanager.common.BridgeServer;
import dev.xcrafttm.mcmanager.common.ChatLog;
import dev.xcrafttm.mcmanager.common.History;
import net.md_5.bungee.api.ChatColor;
import net.md_5.bungee.api.chat.BaseComponent;
import net.md_5.bungee.api.chat.ClickEvent;
import net.md_5.bungee.api.chat.HoverEvent;
import net.md_5.bungee.api.chat.TextComponent;
import net.md_5.bungee.api.config.ServerInfo;
import net.md_5.bungee.api.connection.ProxiedPlayer;
import net.md_5.bungee.api.event.ChatEvent;
import net.md_5.bungee.api.event.PlayerDisconnectEvent;
import net.md_5.bungee.api.event.PostLoginEvent;
import net.md_5.bungee.api.event.ServerConnectedEvent;
import net.md_5.bungee.api.plugin.Listener;
import net.md_5.bungee.api.plugin.Plugin;
import net.md_5.bungee.chat.ComponentSerializer;
import net.md_5.bungee.event.EventHandler;
import net.md_5.bungee.event.EventPriority;

import java.net.InetSocketAddress;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.logging.Level;

/**
 * BungeeCord and Waterfall: the proxy's players, chat and private messages, moves between servers.
 * Same protocol and requests as the Velocity plugin; Java 8 and the chat API every BungeeCord has.
 */
public final class McManagerBungee extends Plugin implements Listener {
    private final long startedAt = System.currentTimeMillis();
    private final Map<UUID, Long> joinedAt = new ConcurrentHashMap<>();
    private final Map<UUID, Long> lastReply = new ConcurrentHashMap<>();
    /** Players this proxy's panel wrote to, each with the time until which their /panelreply belongs here. */
    private final Map<UUID, Long> conversations = new ConcurrentHashMap<>();
    private static final long CONVERSATION_MS = 30 * 60_000L;
    private final ChatLog chat = new ChatLog();
    private BridgeServer bridge;
    private History history;

    @Override
    public void onEnable() {
        history = new History(getDataFolder().toPath(), getLogger());
        JsonObject hello = new JsonObject();
        hello.addProperty("protocol", BridgeServer.PROTOCOL);
        hello.addProperty("plugin_version", getDescription().getVersion());
        String sha = BridgeServer.sha256(getFile().toPath());
        if (sha != null) hello.addProperty("jar_sha256", sha);
        hello.addProperty("platform", "bungee");
        hello.addProperty("software", getProxy().getName());
        hello.addProperty("software_version", getProxy().getVersion());
        JsonArray caps = new JsonArray();
        for (String c : new String[] {"players", "actions", "history", "servers", "chat", "private_chat"}) caps.add(c);
        hello.add("capabilities", caps);
        getProxy().getPluginManager().registerListener(this, this);
        // /panelreply is not a registered command: the backend server's helper has one of the same
        // name, and a proxy command would take every reply away from it (see onChat)
        // BungeeCord runs from the server root
        Path root = Paths.get("").toAbsolutePath();
        bridge = new BridgeServer(root, getLogger(), hello, this::handle);
        try {
            bridge.start();
        } catch (Throwable e) {
            getLogger().log(Level.SEVERE, "Could not open the panel bridge socket", e);
        }
    }

    @Override
    public void onDisable() {
        if (bridge != null) bridge.stop();
        if (history != null) history.close();
    }

    // ---------------------------------------------------------------- events

    private static String ip(ProxiedPlayer p) {
        return p.getSocketAddress() instanceof InetSocketAddress ? ((InetSocketAddress) p.getSocketAddress()).getAddress().getHostAddress() : null;
    }

    @EventHandler
    public void onLogin(PostLoginEvent e) {
        ProxiedPlayer p = e.getPlayer();
        joinedAt.put(p.getUniqueId(), System.currentTimeMillis());
        JsonObject d = new JsonObject();
        d.addProperty("name", p.getName());
        String ip = ip(p);
        if (ip != null) d.addProperty("ip", ip);
        d.addProperty("protocol", p.getPendingConnection().getVersion());
        history.record(p.getUniqueId(), "join", d);
    }

    @EventHandler
    public void onDisconnect(PlayerDisconnectEvent e) {
        JsonObject d = new JsonObject();
        Long since = joinedAt.remove(e.getPlayer().getUniqueId());
        if (since != null) d.addProperty("session_ms", System.currentTimeMillis() - since);
        history.record(e.getPlayer().getUniqueId(), "quit", d);
        conversations.remove(e.getPlayer().getUniqueId());
        lastReply.remove(e.getPlayer().getUniqueId());
    }

    @EventHandler
    public void onServer(ServerConnectedEvent e) {
        JsonObject d = new JsonObject();
        d.addProperty("server", e.getServer().getInfo().getName());
        history.record(e.getPlayer().getUniqueId(), "server", d);
    }

    /**
     * What players say on any backend server passes through the proxy. So does /panelreply (and
     * /preply): it belongs to the proxy only while its own panel has an open private conversation
     * with the player; every other one goes on to the backend server, whose helper has the same
     * command for its panel.
     */
    @EventHandler(priority = EventPriority.HIGHEST)
    public void onChat(ChatEvent e) {
        if (e.isCancelled() || !(e.getSender() instanceof ProxiedPlayer)) return;
        ProxiedPlayer p = (ProxiedPlayer) e.getSender();
        if (!e.isCommand()) {
            chat.add("player", p.getUniqueId(), p.getName(), e.getMessage());
            return;
        }
        String[] parts = e.getMessage().substring(1).trim().split("\\s+", 2);
        String label = parts[0].toLowerCase(java.util.Locale.ROOT);
        if (!label.equals("panelreply") && !label.equals("preply")) return;
        Long until = conversations.get(p.getUniqueId());
        if (until == null || until < System.currentTimeMillis()) {
            conversations.remove(p.getUniqueId());
            return;
        }
        e.setCancelled(true);
        panelReply(p, parts.length > 1 ? parts[1] : "");
    }

    // ---------------------------------------------------------------- requests

    private JsonObject summary(ProxiedPlayer p) {
        JsonObject o = new JsonObject();
        o.addProperty("uuid", p.getUniqueId().toString());
        o.addProperty("name", p.getName());
        o.addProperty("ping", p.getPing());
        o.addProperty("protocol", p.getPendingConnection().getVersion());
        if (p.getServer() != null) o.addProperty("server", p.getServer().getInfo().getName());
        return o;
    }

    private JsonObject serverInfo() {
        JsonObject s = new JsonObject();
        s.addProperty("name", getProxy().getName());
        s.addProperty("version", getProxy().getVersion());
        s.addProperty("max_players", getProxy().getConfig().getPlayerLimit());
        s.addProperty("online_players", getProxy().getOnlineCount());
        s.addProperty("uptime_ms", System.currentTimeMillis() - startedAt);
        JsonArray servers = new JsonArray();
        for (ServerInfo si : getProxy().getServers().values()) {
            JsonObject j = new JsonObject();
            j.addProperty("name", si.getName());
            j.addProperty("address", String.valueOf(si.getSocketAddress()));
            j.addProperty("players", si.getPlayers().size());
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
                for (ProxiedPlayer p : getProxy().getPlayers()) list.add(summary(p));
                o.add("players", list);
                o.add("server", serverInfo());
                return o;
            }
            case "player": {
                ProxiedPlayer p = player(req);
                JsonObject o = summary(p);
                String ip = ip(p);
                if (ip != null) o.addProperty("ip", ip);
                if (p.getLocale() != null) o.addProperty("locale", p.getLocale().toString());
                o.addProperty("proxy", true);
                return o;
            }
            case "player.save":
                return new JsonObject();
            case "chat.history":
                return chat.since(req.has("since") ? req.get("since").getAsLong() : 0);
            case "chat.send":
                return chatSend(req);
            case "chat.private":
                return chatPrivate(req);
            case "luckperms.lookup":
                return dev.xcrafttm.mcmanager.common.LuckPermsLookup.lookup(req.getAsJsonArray("uuids"), getClass().getClassLoader());
            case "player.action":
                return action(req);
            default:
                throw BridgeError.unsupported("not supported on a BungeeCord proxy: " + type);
        }
    }

    private ProxiedPlayer player(JsonObject req) {
        ProxiedPlayer p = getProxy().getPlayer(UUID.fromString(req.get("uuid").getAsString()));
        if (p == null) throw new IllegalStateException("player is not online");
        return p;
    }

    private static boolean has(JsonObject o, String key) {
        return o.has(key) && !o.get(key).isJsonNull();
    }

    private static BaseComponent[] components(JsonElement json) {
        return ComponentSerializer.parse(json.toString());
    }

    private static TextComponent text(String text, ChatColor color) {
        TextComponent t = new TextComponent(text);
        t.setColor(color);
        return t;
    }

    private static BaseComponent[] line(BaseComponent... parts) {
        TextComponent root = new TextComponent("");
        for (BaseComponent p : parts) root.addExtra(p);
        return new BaseComponent[] {root};
    }

    private static TextComponent body(JsonObject req, String message) {
        TextComponent body = req.has("component") && req.get("component").isJsonObject()
                ? new TextComponent(components(req.get("component")))
                : new TextComponent(message);
        body.setColor(ChatColor.WHITE);
        return body;
    }

    private JsonElement chatSend(JsonObject req) {
        String name = req.get("name").getAsString();
        String message = req.get("message").getAsString();
        if (message.trim().isEmpty() || message.length() > 256 || name.length() > 64) throw new IllegalArgumentException("invalid message");
        getProxy().broadcast(line(text("[Panel] ", ChatColor.AQUA), text("<" + name + "> ", ChatColor.WHITE), body(req, message)));
        getLogger().info("[Panel] <" + name + "> " + message);
        chat.add("panel", null, name, message, req.has("component") && req.get("component").isJsonObject() ? req.get("component") : null);
        return new JsonObject();
    }

    /** A panel user writing to one player: "[Panel] Name → you: message [Reply]". */
    @SuppressWarnings("deprecation")
    private JsonElement chatPrivate(JsonObject req) {
        ProxiedPlayer p = player(req);
        String name = req.get("name").getAsString();
        String message = req.get("message").getAsString();
        if (message.trim().isEmpty() || message.length() > 256 || name.length() > 64) throw new IllegalArgumentException("invalid message");
        TextComponent reply = text(" [Reply]", ChatColor.AQUA);
        reply.setClickEvent(new ClickEvent(ClickEvent.Action.SUGGEST_COMMAND, "/panelreply "));
        reply.setHoverEvent(new HoverEvent(HoverEvent.Action.SHOW_TEXT, new BaseComponent[] {new TextComponent("Reply to " + name)}));
        p.sendMessage(line(text("[Panel] ", ChatColor.AQUA), text(name + " → you: ", ChatColor.GRAY), body(req, message), reply));
        getLogger().info("[Panel] " + name + " -> " + p.getName() + ": " + message);
        conversations.put(p.getUniqueId(), System.currentTimeMillis() + CONVERSATION_MS);
        JsonElement component = req.has("component") && req.get("component").isJsonObject() ? req.get("component") : null;
        chat.add("private_out", null, name, message, component, p.getUniqueId(), p.getName());
        return new JsonObject();
    }

    /** /panelreply <message>: a player answering the panel. */
    private void panelReply(ProxiedPlayer p, String text) {
        if (text.trim().isEmpty()) {
            p.sendMessage(text("Usage: /panelreply <message>", ChatColor.GRAY));
            return;
        }
        long now = System.currentTimeMillis();
        Long before = lastReply.put(p.getUniqueId(), now);
        if (before != null && now - before < 1500) {
            p.sendMessage(text("Slow down a little.", ChatColor.RED));
            return;
        }
        String message = text.replaceAll("§.", "").replaceAll("\\p{Cntrl}", "").trim();
        if (message.isEmpty()) return;
        if (message.length() > 256) message = message.substring(0, 256);
        chat.add("private_in", p.getUniqueId(), p.getName(), message, null, null, null);
        getLogger().info(p.getName() + " -> [Panel]: " + message);
        p.sendMessage(line(text("[Panel] ", ChatColor.AQUA), text("you → panel: ", ChatColor.GRAY), text(message, ChatColor.WHITE)));
    }

    private JsonElement action(JsonObject req) {
        JsonObject a = req.getAsJsonObject("action");
        String action = a.get("action").getAsString();
        ProxiedPlayer p = player(req);
        switch (action) {
            case "kick":
                p.disconnect(new TextComponent(has(a, "reason") ? a.get("reason").getAsString() : "Kicked by an operator."));
                break;
            case "message":
                p.sendMessage(components(a.get("message")));
                break;
            case "action_bar":
                p.sendMessage(net.md_5.bungee.api.ChatMessageType.ACTION_BAR, components(a.get("message")));
                break;
            case "title": {
                int in = has(a, "fade_in") ? a.get("fade_in").getAsInt() : 10;
                int stay = has(a, "stay") ? a.get("stay").getAsInt() : 70;
                int out = has(a, "fade_out") ? a.get("fade_out").getAsInt() : 20;
                getProxy().createTitle()
                        .title(components(a.get("title")))
                        .subTitle(has(a, "subtitle") ? components(a.get("subtitle")) : new BaseComponent[] {new TextComponent("")})
                        .fadeIn(in).stay(stay).fadeOut(out)
                        .send(p);
                break;
            }
            case "send_to_server": {
                ServerInfo target = getProxy().getServerInfo(a.get("server").getAsString());
                if (target == null) throw new IllegalArgumentException("unknown server");
                p.connect(target);
                break;
            }
            default:
                throw BridgeError.unsupported("not supported on a BungeeCord proxy: " + action);
        }
        return new JsonObject();
    }
}
