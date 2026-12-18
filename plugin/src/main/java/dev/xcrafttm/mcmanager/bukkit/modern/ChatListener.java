package dev.xcrafttm.mcmanager.bukkit.modern;

import io.papermc.paper.event.player.AsyncChatEvent;
import net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;

import java.util.function.BiConsumer;

/**
 * Paper's chat event (registered only where it and the plain-text serializer exist). It comes
 * after the old {@code AsyncPlayerChatEvent}, and plugins written for Paper cancel or change chat
 * here: at its end the message is what players really read.
 */
public final class ChatListener implements Listener {
    private final BiConsumer<Player, String> record;

    public ChatListener(BiConsumer<Player, String> record) {
        this.record = record;
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onChat(AsyncChatEvent e) {
        record.accept(e.getPlayer(), PlainTextComponentSerializer.plainText().serialize(e.message()));
    }
}
