package dev.xcrafttm.mcmanager.bukkit.modern;

import org.bukkit.Bukkit;
import org.bukkit.World;
import org.bukkit.entity.Entity;
import org.bukkit.plugin.Plugin;

/** Folia's region schedulers (only touched on Folia). */
public final class Folia {
    private Folia() {
    }

    public static void global(Plugin plugin, Runnable task) {
        Bukkit.getGlobalRegionScheduler().execute(plugin, task);
    }

    /** False when the entity is gone. */
    public static boolean entity(Plugin plugin, Entity entity, Runnable task, Runnable retired) {
        return entity.getScheduler().execute(plugin, task, retired, 1L);
    }

    public static void region(Plugin plugin, World world, int chunkX, int chunkZ, Runnable task) {
        Bukkit.getRegionScheduler().execute(plugin, world, chunkX, chunkZ, task);
    }
}
