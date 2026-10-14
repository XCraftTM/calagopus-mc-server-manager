package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import dev.xcrafttm.mcmanager.bukkit.modern.AdvancementListener;
import dev.xcrafttm.mcmanager.bukkit.modern.Modern;
import dev.xcrafttm.mcmanager.common.BridgeServer;
import dev.xcrafttm.mcmanager.common.ChatLog;
import dev.xcrafttm.mcmanager.common.History;
import dev.xcrafttm.mcmanager.common.ModerationState;
import de.tr7zw.changeme.nbtapi.utils.MinecraftVersion;
import org.bukkit.Bukkit;
import org.bukkit.command.PluginCommand;
import org.bukkit.plugin.java.JavaPlugin;

import java.nio.file.Path;
import java.util.logging.Level;

public final class McManagerBukkit extends JavaPlugin {
    private static final String SOCKET_HINT = "unix sockets: the JDK on Java 16+, junixsocket on Linux x86_64/aarch64 before";
    long startedAt = System.currentTimeMillis();
    BridgeServer bridge;
    History history;
    ModerationState state;
    final ChatLog chat = new ChatLog();
    WorldManager worlds;

    static String minecraftVersion() {
        try {
            // Paper: "1.21.11", Spigot: "1.21.11-R0.1-SNAPSHOT"
            return Bukkit.getServer().getClass().getMethod("getMinecraftVersion").invoke(Bukkit.getServer()).toString();
        } catch (Throwable e) {
            return Bukkit.getBukkitVersion().split("-")[0];
        }
    }

    /** 1.13+; older servers have none (the panel derives it from the version). */
    static Integer dataVersion() {
        return Version.atLeast(1, 13) ? BukkitHandler.optional(Modern::dataVersion, null) : null;
    }

    @Override
    public void onEnable() {
        startedAt = System.currentTimeMillis();
        // the bundled Item-NBT-API: no update checks or statistics of its own
        try {
            MinecraftVersion.disableUpdateCheck();
            MinecraftVersion.disableBStats();
            MinecraftVersion.disablePackageWarning();
            MinecraftVersion.replaceLogger(getLogger());
        } catch (Throwable ignored) {
        }
        Path data = getDataFolder().toPath();
        history = new History(data, getLogger());
        state = new ModerationState(data, getLogger());
        worlds = new WorldManager(this);
        // worlds made in the panel: Bukkit itself only loads the main world, its nether and end
        if (!Sync.FOLIA) worlds.loadSaved();

        JsonObject hello = new JsonObject();
        hello.addProperty("protocol", BridgeServer.PROTOCOL);
        hello.addProperty("plugin_version", getDescription().getVersion());
        String sha = BridgeServer.sha256(getFile().toPath());
        if (sha != null) hello.addProperty("jar_sha256", sha);
        hello.addProperty("platform", "bukkit");
        hello.addProperty("software", Bukkit.getName() + (Sync.FOLIA ? " (Folia)" : ""));
        hello.addProperty("software_version", Bukkit.getVersion());
        hello.addProperty("minecraft_version", minecraftVersion());
        Integer dv = dataVersion();
        if (dv != null) hello.addProperty("data_version", dv);
        JsonArray caps = new JsonArray();
        for (String c : new String[] {"players", "player", "inventory", "actions", "history", "freeze", "mute", "chat", "private_chat", "load", "surface", "pregenerate", "worlds"}) caps.add(c);
        hello.add("capabilities", caps);

        Path root = Bukkit.getWorldContainer().toPath().toAbsolutePath().normalize();
        bridge = new BridgeServer(root, getLogger(), hello, new BukkitHandler(this));
        try {
            bridge.start();
        } catch (Throwable e) {
            getLogger().log(Level.SEVERE, "Could not open the panel bridge socket (" + SOCKET_HINT + ").", e);
        }
        Events events = new Events(this);
        Bukkit.getPluginManager().registerEvents(events, this);
        if (Version.atLeast(1, 12)) {
            try {
                Bukkit.getPluginManager().registerEvents(new AdvancementListener(events::onAdvancement), this);
            } catch (Throwable e) {
                getLogger().fine("advancements are not available: " + e);
            }
        }
        PluginCommand reply = getCommand("panelreply");
        if (reply != null) reply.setExecutor(new PrivateChat(this));
    }

    @Override
    public void onDisable() {
        if (bridge != null) bridge.stop();
        if (history != null) history.close();
        if (state != null) state.save();
    }
}
