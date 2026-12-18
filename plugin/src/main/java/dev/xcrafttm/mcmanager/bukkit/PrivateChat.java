package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.JsonElement;
import net.md_5.bungee.api.ChatColor;
import net.md_5.bungee.api.chat.BaseComponent;
import net.md_5.bungee.api.chat.ClickEvent;
import net.md_5.bungee.api.chat.HoverEvent;
import net.md_5.bungee.api.chat.TextComponent;
import org.bukkit.command.Command;
import org.bukkit.command.CommandExecutor;
import org.bukkit.command.CommandSender;
import org.bukkit.entity.Player;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Private messages between panel users and players: the panel's message arrives with a [Reply]
 * button, and {@code /panelreply <message>} answers into the panel's chat. The BungeeCord chat API
 * works on Spigot and Paper alike.
 */
final class PrivateChat implements CommandExecutor {
    private static final long COOLDOWN_MS = 1500;
    private final McManagerBukkit plugin;
    private final Map<UUID, Long> last = new ConcurrentHashMap<>();
    /** Players somebody from the panel wrote to since the server started: only they have anyone to answer. */
    private final java.util.Set<UUID> contacted = ConcurrentHashMap.newKeySet();

    PrivateChat(McManagerBukkit plugin) {
        this.plugin = plugin;
    }

    /** A panel user wrote to this player: /panelreply now has somebody to reach. */
    void contacted(UUID player) {
        contacted.add(player);
    }

    /** "[Panel] Name → you: message [Reply]" */
    static BaseComponent[] toPlayer(String from, String message, JsonElement component) {
        // only chat API that exists since 1.8: plain components joined with addExtra
        BaseComponent[] body = component != null ? Control.components(component, message) : new BaseComponent[] {new TextComponent(message)};
        TextComponent text = new TextComponent(body);
        text.setColor(ChatColor.WHITE);
        TextComponent reply = new TextComponent(" [Reply]");
        reply.setColor(ChatColor.AQUA);
        reply.setClickEvent(new ClickEvent(ClickEvent.Action.SUGGEST_COMMAND, "/panelreply "));
        reply.setHoverEvent(hover("Reply to " + from));
        TextComponent tag = new TextComponent("[Panel] ");
        tag.setColor(ChatColor.AQUA);
        TextComponent who = new TextComponent(from + " → you: ");
        who.setColor(ChatColor.GRAY);
        TextComponent root = new TextComponent("");
        root.addExtra(tag);
        root.addExtra(who);
        root.addExtra(text);
        root.addExtra(reply);
        return new BaseComponent[] {root};
    }

    @SuppressWarnings("deprecation")
    private static HoverEvent hover(String text) {
        return new HoverEvent(HoverEvent.Action.SHOW_TEXT, new BaseComponent[] {new TextComponent(text)});
    }

    @Override
    public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        if (!(sender instanceof Player)) {
            sender.sendMessage("Only players can reply to the panel.");
            return true;
        }
        Player p = (Player) sender;
        if (args.length == 0) {
            p.sendMessage(ChatColor.GRAY + "Usage: /" + label + " <message>");
            return true;
        }
        if (plugin.state.isMuted(p.getUniqueId())) {
            p.sendMessage(ChatColor.RED + "You are muted.");
            return true;
        }
        // not a second chat channel into the panel: an answer needs a message to answer
        if (!contacted.contains(p.getUniqueId())) {
            p.sendMessage(ChatColor.GRAY + "Nobody from the panel has written to you.");
            return true;
        }
        long now = System.currentTimeMillis();
        Long before = last.put(p.getUniqueId(), now);
        if (before != null && now - before < COOLDOWN_MS) {
            p.sendMessage(ChatColor.RED + "Slow down a little.");
            return true;
        }
        String message = ChatColor.stripColor(String.join(" ", args)).replaceAll("\\p{Cntrl}", "").trim();
        if (message.isEmpty()) return true;
        if (message.length() > 256) message = message.substring(0, 256);
        plugin.chat.add("private_in", p.getUniqueId(), p.getName(), message, null, null, null);
        plugin.getLogger().info(p.getName() + " -> [Panel]: " + message);
        TextComponent tag = new TextComponent("[Panel] ");
        tag.setColor(ChatColor.AQUA);
        TextComponent who = new TextComponent("you → panel: ");
        who.setColor(ChatColor.GRAY);
        TextComponent text = new TextComponent(message);
        text.setColor(ChatColor.WHITE);
        TextComponent root = new TextComponent("");
        root.addExtra(tag);
        root.addExtra(who);
        root.addExtra(text);
        p.spigot().sendMessage(root);
        return true;
    }
}
