package dev.xcrafttm.mcmanager.bukkit;

import dev.xcrafttm.mcmanager.bukkit.modern.Folia;
import org.bukkit.Bukkit;
import org.bukkit.entity.Entity;
import org.bukkit.plugin.Plugin;

import java.util.concurrent.Callable;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;

/**
 * Runs Bukkit API calls on the right thread: the main thread on Spigot/Paper, the entity's region
 * (or the global region) on Folia.
 */
final class Sync {
    static final boolean FOLIA = classExists("io.papermc.paper.threadedregions.RegionizedServer");
    private static final long TIMEOUT_SECONDS = 8;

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
        if (FOLIA) {
            CompletableFuture<T> f = new CompletableFuture<>();
            Folia.global(plugin, () -> complete(f, task));
            return await(f);
        }
        return await(Bukkit.getScheduler().callSyncMethod(plugin, task));
    }

    /** Work on one entity (inventory, health, teleport, ...). */
    static <T> T entity(Plugin plugin, Entity entity, Callable<T> task) throws Exception {
        if (FOLIA) {
            CompletableFuture<T> f = new CompletableFuture<>();
            boolean scheduled = Folia.entity(plugin, entity, () -> complete(f, task), () -> f.completeExceptionally(new IllegalStateException("player left")));
            if (!scheduled) throw new IllegalStateException("player is not online");
            return await(f);
        }
        return global(plugin, task);
    }

    /** Work on a chunk's region (block lookups, chunk loading). */
    static <T> T region(Plugin plugin, org.bukkit.World world, int chunkX, int chunkZ, Callable<T> task) throws Exception {
        if (FOLIA) {
            CompletableFuture<T> f = new CompletableFuture<>();
            Folia.region(plugin, world, chunkX, chunkZ, () -> complete(f, task));
            return await(f);
        }
        return global(plugin, task);
    }

    private static <T> void complete(CompletableFuture<T> f, Callable<T> task) {
        try {
            f.complete(task.call());
        } catch (Throwable e) {
            f.completeExceptionally(e);
        }
    }

    private static <T> T await(java.util.concurrent.Future<T> f) throws Exception {
        try {
            return f.get(TIMEOUT_SECONDS, TimeUnit.SECONDS);
        } catch (java.util.concurrent.ExecutionException e) {
            if (e.getCause() instanceof Exception) throw (Exception) e.getCause();
            throw e;
        } catch (java.util.concurrent.TimeoutException e) {
            throw new IllegalStateException("the server did not run the request in time (lagging?)");
        }
    }
}
