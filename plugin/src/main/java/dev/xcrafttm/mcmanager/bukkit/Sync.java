package dev.xcrafttm.mcmanager.bukkit;

import dev.xcrafttm.mcmanager.bukkit.modern.Folia;
import dev.xcrafttm.mcmanager.common.MainThreadCall;
import org.bukkit.Bukkit;
import org.bukkit.entity.Entity;
import org.bukkit.plugin.Plugin;

import java.util.concurrent.Callable;

/**
 * Runs Bukkit API calls on the right thread: the main thread on Spigot/Paper, the entity's region
 * (or the global region) on Folia.
 *
 * The calling bridge thread waits as long as its request allows (the panel's {@code timeout_ms},
 * 8 s without one, see {@link dev.xcrafttm.mcmanager.common.Budget}). Work the server didn't start
 * by then is abandoned and never runs (the panel is told {@code not_run}); work that has started
 * finishes (the panel is told {@code still_running}).
 */
final class Sync {
    static final boolean FOLIA = classExists("io.papermc.paper.threadedregions.RegionizedServer");

    private Sync() {
    }

    private static boolean classExists(String name) {
        try {
            Class.forName(name);
            return true;
        } catch (ClassNotFoundException e) {
            return false;
        }
    }

    /** Global work (player lists, ban lists, world info). */
    static <T> T global(Plugin plugin, Callable<T> task) throws Exception {
        if (Bukkit.isPrimaryThread()) return task.call();
        MainThreadCall<T> call = new MainThreadCall<>(task);
        if (FOLIA) Folia.global(plugin, call);
        else Bukkit.getScheduler().runTask(plugin, call);
        return call.await();
    }

    /** Work on one entity (inventory, health, teleport, ...). */
    static <T> T entity(Plugin plugin, Entity entity, Callable<T> task) throws Exception {
        if (FOLIA) {
            MainThreadCall<T> call = new MainThreadCall<>(task);
            boolean scheduled = Folia.entity(plugin, entity, call, () -> call.fail(new IllegalStateException("player left")));
            if (!scheduled) throw new IllegalStateException("player is not online");
            return call.await();
        }
        return global(plugin, task);
    }

    /** Work on a chunk's region (block lookups, chunk loading). */
    static <T> T region(Plugin plugin, org.bukkit.World world, int chunkX, int chunkZ, Callable<T> task) throws Exception {
        if (FOLIA) {
            MainThreadCall<T> call = new MainThreadCall<>(task);
            Folia.region(plugin, world, chunkX, chunkZ, call);
            return call.await();
        }
        return global(plugin, task);
    }
}
