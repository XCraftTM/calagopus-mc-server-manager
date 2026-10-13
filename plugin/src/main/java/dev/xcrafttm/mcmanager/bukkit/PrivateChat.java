package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.JsonElement;
import net.md_5.bungee.api.ChatColor;
import net.md_5.bungee.api.chat.BaseComponent;
import net.md_5.bungee.api.chat.ClickEvent;
import net.md_5.bungee.api.chat.ComponentBuilder;
import net.md_5.bungee.api.chat.HoverEvent;
import net.md_5.bungee.api.chat.TextComponent;
import net.md_5.bungee.api.chat.hover.content.Text;
import net.md_5.bungee.chat.ComponentSerializer;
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

    PrivateChat(McManagerBukkit plugin) {
        this.plugin = plugin;
    }

    /** "[Panel] Name → you: message [Reply]" */
    static BaseComponent[] toPlayer(String from, String message, JsonElement component) {
        BaseComponent[] body;
        try {
            body = component != null ? ComponentSerializer.parse(component.toString()) : new BaseComponent[] {new TextComponent(message)};
        } catch (Throwable e) {
            body = new BaseComponent[] {new TextComponent(message)};
        }
        for (BaseComponent c : body) if (c.getColorRaw() == null) c.setColor(ChatColor.WHITE);
        TextComponent reply = new TextComponent(" [Reply]");
        reply.setColor(ChatColor.AQUA);
        reply.setClickEvent(new ClickEvent(ClickEvent.Action.SUGGEST_COMMAND, "/panelreply "));
        reply.setHoverEvent(new HoverEvent(HoverEvent.Action.SHOW_TEXT, new Text("Reply to " + from)));
        return new ComponentBuilder("[Panel] ").color(ChatColor.AQUA)
                .append(from + " → you: ", ComponentBuilder.FormatRetention.NONE).color(ChatColor.GRAY)
                .append(body, ComponentBuilder.FormatRetention.NONE)
                .append(reply, ComponentBuilder.FormatRetention.NONE)
                .create();
    }

    @Override
    public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        if (!(sender instanceof Player p)) {
            sender.sendMessage("Only players can reply to the panel.");
            return true;
        }
        if (args.length == 0) {
            p.sendMessage(ChatColor.GRAY + "Usage: /" + label + " <message>");
            return true;
        }
        if (plugin.state.isMuted(p.getUniqueId())) {
            p.sendMessage(ChatColor.RED + "You are muted.");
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
        p.spigot().sendMessage(new ComponentBuilder("[Panel] ").color(ChatColor.AQUA)
                .append("you → panel: ", ComponentBuilder.FormatRetention.NONE).color(ChatColor.GRAY)
                .append(message, ComponentBuilder.FormatRetention.NONE).color(ChatColor.WHITE)
                .create());
        return true;
    }
}
