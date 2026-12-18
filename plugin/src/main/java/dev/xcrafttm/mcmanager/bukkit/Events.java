package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.JsonObject;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.command.Command;
import org.bukkit.command.CommandMap;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Player;
import org.bukkit.entity.Projectile;
import org.bukkit.event.Cancellable;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.block.SignChangeEvent;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.inventory.InventoryType;
import org.bukkit.event.player.AsyncPlayerChatEvent;
import org.bukkit.event.player.PlayerChangedWorldEvent;
import org.bukkit.event.player.PlayerCommandPreprocessEvent;
import org.bukkit.event.player.PlayerDropItemEvent;
import org.bukkit.event.player.PlayerEditBookEvent;
import org.bukkit.event.player.PlayerGameModeChangeEvent;
import org.bukkit.event.player.PlayerInteractEntityEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerKickEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerPortalEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.event.player.PlayerTeleportEvent;
import org.bukkit.inventory.ItemStack;

import java.util.Arrays;
import java.util.HashSet;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/** Records player history and enforces panel-side freezes and mutes. */
final class Events implements Listener {
    private final McManagerBukkit plugin;
    private final Map<UUID, Long> joinedAt = new ConcurrentHashMap<>();
    /** Where a frozen player was just put back to: the teleport that follows is ours. */
    private final Map<UUID, Location> stay = new ConcurrentHashMap<>();
    private final Map<UUID, Long> notified = new ConcurrentHashMap<>();
    /** Paper's chat event records what was said (see {@link dev.xcrafttm.mcmanager.bukkit.modern.ChatListener}); the old one must not log it again. */
    volatile boolean modernChat;

    Events(McManagerBukkit plugin) {
        this.plugin = plugin;
    }

    private boolean frozen(Entity e) {
        return e instanceof Player && plugin.state.isFrozen(e.getUniqueId());
    }

    private boolean muted(Entity e) {
        return e instanceof Player && plugin.state.isMuted(e.getUniqueId());
    }

    /** Tells the player why nothing happens, at most every three seconds. */
    private void notify(Player p, String message) {
        long now = System.currentTimeMillis();
        Long before = notified.get(p.getUniqueId());
        if (before != null && now - before < 3000) return;
        notified.put(p.getUniqueId(), now);
        p.sendMessage(message);
    }

    private void refuse(Cancellable e, Player p, String message) {
        e.setCancelled(true);
        notify(p, message);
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
        stay.remove(p.getUniqueId());
        notified.remove(p.getUniqueId());
        plugin.ownTeleports.remove(p.getUniqueId());
        if (plugin.handler != null) plugin.handler.forget(p.getUniqueId());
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

    /** From {@link dev.xcrafttm.mcmanager.bukkit.modern.AdvancementListener} (1.12+). */
    void onAdvancement(Player p, String key) {
        JsonObject d = new JsonObject();
        d.addProperty("advancement", key);
        plugin.history.record(p.getUniqueId(), "advancement", d);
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

    // ---------------------------------------------------------------- freeze

    private static final String FROZEN = "§cYou are frozen.";

    /**
     * A frozen player stays where they are, but may look around, and falls when in mid-air (held
     * there, the server would kick them for flying).
     */
    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onMove(PlayerMoveEvent e) {
        Player p = e.getPlayer();
        if (!plugin.state.isFrozen(p.getUniqueId()) || e.getTo() == null) return;
        Location from = e.getFrom(), to = e.getTo();
        boolean sideways = from.getX() != to.getX() || from.getZ() != to.getZ();
        boolean up = to.getY() > from.getY();
        if (!sideways && !up) return;
        Location keep = from.clone();
        keep.setYaw(to.getYaw());
        keep.setPitch(to.getPitch());
        if (to.getY() < from.getY() && !onGround(p) && free(keep, to.getY())) keep.setY(to.getY());
        // the server moves the player there with a teleport: see onTeleport
        stay.put(p.getUniqueId(), keep);
        e.setTo(keep);
    }

    @SuppressWarnings("deprecation")
    private static boolean onGround(Player p) {
        return p.isOnGround();
    }

    /** True when the player's column has room at the lower y. */
    private static boolean free(Location column, double y) {
        try {
            return column.getWorld() != null && !column.getWorld().getBlockAt(column.getBlockX(), (int) Math.floor(y), column.getBlockZ()).getType().isSolid();
        } catch (Throwable e) {
            return false;
        }
    }

    /** Ender pearls, chorus fruit, portals and other plugins' commands (/home, /spawn, /tpa, ...). */
    private void freezeTeleport(PlayerTeleportEvent e) {
        Player p = e.getPlayer();
        UUID id = p.getUniqueId();
        if (!plugin.state.isFrozen(id)) return;
        // a teleport the panel asked for
        Long own = plugin.ownTeleports.get(id);
        if (own != null && own > System.currentTimeMillis()) return;
        Location from = e.getFrom(), to = e.getTo();
        if (to == null) return;
        // onMove putting the player back (the server does that with a teleport)
        Location kept = stay.remove(id);
        if (kept != null && kept.getWorld() == to.getWorld() && kept.getX() == to.getX() && kept.getY() == to.getY() && kept.getZ() == to.getZ()) return;
        // (the server's idea of "here" can be a fraction of a block off the last move event's)
        if (from.getWorld() == to.getWorld() && Math.abs(from.getX() - to.getX()) <= 0.5 && Math.abs(from.getZ() - to.getZ()) <= 0.5 && to.getY() <= from.getY() + 0.5) return;
        refuse(e, p, FROZEN);
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onTeleport(PlayerTeleportEvent e) {
        freezeTeleport(e);
    }

    /** Portals have an event (and a handler list) of their own. */
    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onPortal(PlayerPortalEvent e) {
        freezeTeleport(e);
    }

    // not ignoreCancelled: clicks into the air arrive "cancelled" and still use the item in hand (an ender pearl)
    @EventHandler(priority = EventPriority.HIGHEST)
    public void onInteract(PlayerInteractEvent e) {
        if (frozen(e.getPlayer())) refuse(e, e.getPlayer(), FROZEN);
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onInteractEntity(PlayerInteractEntityEvent e) {
        if (frozen(e.getPlayer())) refuse(e, e.getPlayer(), FROZEN);
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onBreak(BlockBreakEvent e) {
        if (frozen(e.getPlayer())) refuse(e, e.getPlayer(), FROZEN);
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onPlace(BlockPlaceEvent e) {
        if (frozen(e.getPlayer())) refuse(e, e.getPlayer(), FROZEN);
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onDrop(PlayerDropItemEvent e) {
        if (frozen(e.getPlayer())) refuse(e, e.getPlayer(), FROZEN);
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onAttack(EntityDamageByEntityEvent e) {
        Entity attacker = e.getDamager();
        // arrows and potions shot before the freeze
        if (attacker instanceof Projectile && ((Projectile) attacker).getShooter() instanceof Player) attacker = (Player) ((Projectile) attacker).getShooter();
        if (frozen(attacker)) refuse(e, (Player) attacker, FROZEN);
    }

    // ---------------------------------------------------------------- mute

    private static final String MUTED = "§cYou are muted.";

    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = true)
    @SuppressWarnings("deprecation")
    public void onChat(AsyncPlayerChatEvent e) {
        if (plugin.state.isMuted(e.getPlayer().getUniqueId())) {
            e.setCancelled(true);
            e.getPlayer().sendMessage(MUTED);
        }
    }

    /**
     * What players actually said (after mutes and other plugins), for the panel's chat view. Only
     * where the server has no newer chat event: on Paper a plugin can still cancel that one after
     * this one has passed.
     */
    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    @SuppressWarnings("deprecation")
    public void onChatLog(AsyncPlayerChatEvent e) {
        if (modernChat) return;
        plugin.chat.add("player", e.getPlayer().getUniqueId(), e.getPlayer().getName(), e.getMessage());
    }

    /** From {@link dev.xcrafttm.mcmanager.bukkit.modern.ChatListener} (Paper). */
    void onModernChat(Player p, String message) {
        plugin.chat.add("player", p.getUniqueId(), p.getName(), message);
    }

    /** Commands that talk to other players: vanilla's and EssentialsX's, by every name they answer to. */
    private static final Set<String> CHAT_COMMANDS = new HashSet<>(Arrays.asList(
            "msg", "tell", "w", "whisper", "m", "pm", "r", "reply", "me", "say", "teammsg", "tm", "mail",
            "emsg", "etell", "ewhisper", "er", "ereply"));
    /** Short names another plugin may use for something else: only blocked as typed, not as some command's alias. */
    private static final Set<String> AMBIGUOUS = new HashSet<>(Arrays.asList("w", "m", "r", "tm", "er"));
    private static volatile CommandMap commandMap;
    private static volatile boolean commandMapLooked;

    /** The server's command map (CraftServer#getCommandMap on every version; API only on newer Paper). */
    private static CommandMap commandMap() {
        if (!commandMapLooked) {
            try {
                commandMap = (CommandMap) Bukkit.getServer().getClass().getMethod("getCommandMap").invoke(Bukkit.getServer());
            } catch (Throwable e) {
                commandMap = null;
            }
            commandMapLooked = true;
        }
        return commandMap;
    }

    private static String bare(String label) {
        String l = label.toLowerCase(Locale.ROOT);
        int colon = l.lastIndexOf(':');
        return colon >= 0 ? l.substring(colon + 1) : l;
    }

    /**
     * True for a command line that sends chat: "/msg", "/minecraft:me", "/essentials:r", "/ME", and
     * any alias the server resolves to one of them ("/t" and "/epm" of EssentialsX).
     */
    static boolean isChatCommand(String line) {
        String s = line.trim();
        while (s.startsWith("/")) s = s.substring(1);
        String[] parts = s.split("\\s+", 2);
        if (parts[0].isEmpty()) return false;
        String typed = parts[0].toLowerCase(Locale.ROOT);
        if (CHAT_COMMANDS.contains(bare(typed))) return true;
        try {
            CommandMap map = commandMap();
            Command command = map == null ? null : map.getCommand(typed);
            if (command == null) return false;
            if (named(command.getName())) return true;
            for (String alias : command.getAliases()) {
                if (named(alias)) return true;
            }
        } catch (Throwable ignored) {
            // a command map that doesn't answer: the list above has to do
        }
        return false;
    }

    private static boolean named(String name) {
        String n = bare(name);
        return CHAT_COMMANDS.contains(n) && !AMBIGUOUS.contains(n);
    }

    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = true)
    public void onCommand(PlayerCommandPreprocessEvent e) {
        if (!plugin.state.isMuted(e.getPlayer().getUniqueId())) return;
        if (isChatCommand(e.getMessage())) {
            e.setCancelled(true);
            e.getPlayer().sendMessage(MUTED);
        }
    }

    /** Signs, books and item names are chat by other means. */
    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = true)
    public void onSign(SignChangeEvent e) {
        if (!muted(e.getPlayer())) return;
        for (String line : e.getLines()) {
            if (line != null && !line.trim().isEmpty()) {
                refuse(e, e.getPlayer(), MUTED);
                return;
            }
        }
    }

    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = true)
    public void onBook(PlayerEditBookEvent e) {
        if (muted(e.getPlayer())) refuse(e, e.getPlayer(), MUTED);
    }

    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = true)
    public void onAnvil(InventoryClickEvent e) {
        if (e.getInventory().getType() != InventoryType.ANVIL || e.getRawSlot() != 2 || !muted(e.getWhoClicked())) return;
        if (!name(e.getCurrentItem()).equals(name(e.getInventory().getItem(0)))) refuse(e, (Player) e.getWhoClicked(), MUTED);
    }

    private static String name(ItemStack item) {
        if (item == null || !item.hasItemMeta() || !item.getItemMeta().hasDisplayName()) return "";
        return String.valueOf(item.getItemMeta().getDisplayName());
    }
}
