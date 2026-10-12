package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.JsonObject;
import org.bukkit.Location;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.player.AsyncPlayerChatEvent;
import org.bukkit.event.player.PlayerAdvancementDoneEvent;
import org.bukkit.event.player.PlayerChangedWorldEvent;
import org.bukkit.event.player.PlayerCommandPreprocessEvent;
import org.bukkit.event.player.PlayerGameModeChangeEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerKickEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerQuitEvent;

import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/** Records player history and enforces panel-side freezes and mutes. */
final class Events implements Listener {
    private final McManagerBukkit plugin;
    private final Map<UUID, Long> joinedAt = new ConcurrentHashMap<>();

    Events(McManagerBukkit plugin) {
        this.plugin = plugin;
    }

    private static JsonObject at(Location l) {
        JsonObject o = new JsonObject();
        if (l.getWorld() != null) o.addProperty("dimension", BukkitHandler.dimension(l.getWorld()));
        o.addProperty("x", Math.round(l.getX() * 10) / 10.0);
        o.addProperty("y", Math.round(l.getY() * 10) / 10.0);
        o.addProperty("z", Math.round(l.getZ() * 10) / 10.0);
        return o;
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onJoin(PlayerJoinEvent e) {
        Player p = e.getPlayer();
        joinedAt.put(p.getUniqueId(), System.currentTimeMillis());
        JsonObject d = at(p.getLocation());
        d.addProperty("name", p.getName());
        if (p.getAddress() != null && p.getAddress().getAddress() != null) d.addProperty("ip", p.getAddress().getAddress().getHostAddress());
        plugin.history.record(p.getUniqueId(), "join", d);
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onQuit(PlayerQuitEvent e) {
        Player p = e.getPlayer();
        JsonObject d = at(p.getLocation());
        Long since = joinedAt.remove(p.getUniqueId());
        if (since != null) d.addProperty("session_ms", System.currentTimeMillis() - since);
        plugin.history.record(p.getUniqueId(), "quit", d);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    @SuppressWarnings("deprecation")
    public void onKick(PlayerKickEvent e) {
        JsonObject d = new JsonObject();
        d.addProperty("reason", e.getReason());
        plugin.history.record(e.getPlayer().getUniqueId(), "kick", d);
    }

    @EventHandler(priority = EventPriority.MONITOR)
    @SuppressWarnings("deprecation")
    public void onDeath(PlayerDeathEvent e) {
        Player p = e.getEntity();
        JsonObject d = at(p.getLocation());
        if (e.getDeathMessage() != null) d.addProperty("message", e.getDeathMessage());
        Player killer = p.getKiller();
        if (killer != null) {
            d.addProperty("killer", killer.getName());
            d.addProperty("killer_uuid", killer.getUniqueId().toString());
            JsonObject k = at(killer.getLocation());
            k.addProperty("victim", p.getName());
            k.addProperty("victim_uuid", p.getUniqueId().toString());
            plugin.history.record(killer.getUniqueId(), "kill", k);
        }
        d.addProperty("level", p.getLevel());
        plugin.history.record(p.getUniqueId(), "death", d);
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onAdvancement(PlayerAdvancementDoneEvent e) {
        String key = e.getAdvancement().getKey().toString();
        if (key.contains(":recipes/")) return;
        JsonObject d = new JsonObject();
        d.addProperty("advancement", key);
        plugin.history.record(e.getPlayer().getUniqueId(), "advancement", d);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onGameMode(PlayerGameModeChangeEvent e) {
        JsonObject d = new JsonObject();
        d.addProperty("from", e.getPlayer().getGameMode().name().toLowerCase(Locale.ROOT));
        d.addProperty("to", e.getNewGameMode().name().toLowerCase(Locale.ROOT));
        plugin.history.record(e.getPlayer().getUniqueId(), "gamemode", d);
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onWorld(PlayerChangedWorldEvent e) {
        JsonObject d = at(e.getPlayer().getLocation());
        d.addProperty("from", BukkitHandler.dimension(e.getFrom()));
        plugin.history.record(e.getPlayer().getUniqueId(), "world", d);
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onMove(PlayerMoveEvent e) {
        if (!plugin.state.isFrozen(e.getPlayer().getUniqueId()) || e.getTo() == null) return;
        Location from = e.getFrom(), to = e.getTo();
        if (from.getX() != to.getX() || from.getY() != to.getY() || from.getZ() != to.getZ()) {
            Location keep = from.clone();
            keep.setYaw(to.getYaw());
            keep.setPitch(to.getPitch());
            e.setTo(keep);
        }
    }

    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = true)
    @SuppressWarnings("deprecation")
    public void onChat(AsyncPlayerChatEvent e) {
        if (plugin.state.isMuted(e.getPlayer().getUniqueId())) {
            e.setCancelled(true);
            e.getPlayer().sendMessage("§cYou are muted.");
        }
    }

    /** What players actually said (after mutes and other plugins), for the panel's chat view. */
    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    @SuppressWarnings("deprecation")
    public void onChatLog(AsyncPlayerChatEvent e) {
        plugin.chat.add("player", e.getPlayer().getUniqueId(), e.getPlayer().getName(), e.getMessage());
    }

    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = true)
    public void onCommand(PlayerCommandPreprocessEvent e) {
        if (!plugin.state.isMuted(e.getPlayer().getUniqueId())) return;
        String cmd = e.getMessage().toLowerCase(Locale.ROOT);
        for (String blocked : new String[] {"/msg ", "/tell ", "/w ", "/me ", "/say ", "/teammsg ", "/tm "}) {
            if (cmd.startsWith(blocked)) {
                e.setCancelled(true);
                e.getPlayer().sendMessage("§cYou are muted.");
                return;
            }
        }
    }
}
