package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import dev.xcrafttm.mcmanager.common.BridgeServer;
import dev.xcrafttm.mcmanager.common.ChatLog;
import dev.xcrafttm.mcmanager.common.History;
import dev.xcrafttm.mcmanager.common.ModerationState;
import org.bukkit.Bukkit;
import org.bukkit.plugin.java.JavaPlugin;

import java.nio.file.Path;
import java.util.logging.Level;

public final class McManagerBukkit extends JavaPlugin {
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

    @SuppressWarnings("deprecation")
    static Integer dataVersion() {
        try {
            return Bukkit.getUnsafe().getDataVersion();
        } catch (Throwable e) {
            return null;
        }
    }

    @Override
    public void onEnable() {
        startedAt = System.currentTimeMillis();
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
            getLogger().log(Level.SEVERE, "Could not open the panel bridge socket. Unix domain sockets need Java 16+ on Linux.", e);
        }
        Bukkit.getPluginManager().registerEvents(new Events(this), this);
        var reply = getCommand("panelreply");
        if (reply != null) reply.setExecutor(new PrivateChat(this));
    }

    @Override
    public void onDisable() {
        if (bridge != null) bridge.stop();
        if (history != null) history.close();
        if (state != null) state.save();
    }
}
