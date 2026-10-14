package dev.xcrafttm.mcmanager.bukkit.modern;

import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerAdvancementDoneEvent;

import java.util.function.BiConsumer;

/** 1.12+: completed advancements (registered only where the event exists). */
public final class AdvancementListener implements Listener {
    private final BiConsumer<Player, String> record;

    public AdvancementListener(BiConsumer<Player, String> record) {
        this.record = record;
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onAdvancement(PlayerAdvancementDoneEvent e) {
        String key = e.getAdvancement().getKey().toString();
        if (!key.contains(":recipes/")) record.accept(e.getPlayer(), key);
    }
}
