package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import dev.xcrafttm.mcmanager.bukkit.modern.Modern;
import org.bukkit.Bukkit;
import org.bukkit.World;
import org.bukkit.WorldCreator;
import org.bukkit.WorldType;
import org.bukkit.entity.Player;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Comparator;
import java.util.Locale;
import java.util.logging.Level;
import java.util.stream.Stream;

/**
 * Worlds the panel creates, deletes and recreates while the server runs.
 *
 * Bukkit refuses to unload the main overworld (the server's spawn, player data and scoreboards
 * hang off it), so the panel recreates that one with a restart; every other world (the main
 * world's nether and end, and extra worlds) is kicked empty, unloaded, deleted and made again
 * here. Worlds created here are remembered in {@code worlds.json} and loaded on every start, since
 * Bukkit itself only loads the main world and its nether and end.
 */
final class WorldManager {
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
    private final McManagerBukkit plugin;
    private final Path file;

    WorldManager(McManagerBukkit plugin) {
        this.plugin = plugin;
        this.file = plugin.getDataFolder().toPath().resolve("worlds.json");
    }

    // ---------------------------------------------------------------- persistence

    private synchronized JsonObject saved() {
        try {
            if (Files.exists(file)) return JsonParser.parseString(new String(Files.readAllBytes(file), StandardCharsets.UTF_8)).getAsJsonObject();
        } catch (Exception e) {
            plugin.getLogger().log(Level.WARNING, "Could not read worlds.json", e);
        }
        return new JsonObject();
    }

    private synchronized void save(JsonObject worlds) {
        try {
            Files.createDirectories(file.getParent());
            Files.write(file, GSON.toJson(worlds).getBytes(StandardCharsets.UTF_8));
        } catch (IOException e) {
            plugin.getLogger().log(Level.WARNING, "Could not write worlds.json", e);
        }
    }

    private void remember(String name, JsonObject spec) {
        JsonObject all = saved();
        all.add(name, spec);
        save(all);
    }

    private void forget(String name) {
        JsonObject all = saved();
        if (all.remove(name) != null) save(all);
    }

    /** Loads the worlds made by the panel (at startup). */
    void loadSaved() {
        for (java.util.Map.Entry<String, JsonElement> e : saved().entrySet()) {
            if (Bukkit.getWorld(e.getKey()) != null) continue;
            try {
                Bukkit.createWorld(creator(e.getKey(), e.getValue().getAsJsonObject()));
                plugin.getLogger().info("Loaded world " + e.getKey());
            } catch (Throwable t) {
                plugin.getLogger().log(Level.WARNING, "Could not load world " + e.getKey(), t);
            }
        }
    }

    // ---------------------------------------------------------------- helpers

    static WorldCreator creator(String name, JsonObject spec) {
        WorldCreator c = new WorldCreator(name);
        if (spec.has("environment")) c.environment(World.Environment.valueOf(spec.get("environment").getAsString().toUpperCase(Locale.ROOT)));
        if (spec.has("seed") && !spec.get("seed").isJsonNull()) c.seed(spec.get("seed").getAsLong());
        String type = spec.has("type") ? spec.get("type").getAsString().toUpperCase(Locale.ROOT) : "NORMAL";
        c.type(WorldType.valueOf(type));
        if (spec.has("generator_settings") && !spec.get("generator_settings").isJsonNull()) c.generatorSettings(spec.get("generator_settings").getAsString());
        if (spec.has("structures")) c.generateStructures(spec.get("structures").getAsBoolean());
        return c;
    }

    private static boolean isMain(World w) {
        return Bukkit.getWorlds().get(0).equals(w);
    }

    /**
     * The folder holding only this world. Paper 26.x keeps the main level's dimensions (and extra
     * worlds) in {@code <level>/dimensions/<ns>/<key>}; older servers give each world its own folder.
     */
    static Path folder(World w) {
        Path root = Bukkit.getWorldContainer().toPath().toAbsolutePath().normalize();
        World main = Bukkit.getWorlds().get(0);
        Path mainFolder = main.getWorldFolder().toPath().toAbsolutePath().normalize();
        Path f = w.getWorldFolder().toPath().toAbsolutePath().normalize();
        if (!w.equals(main) && (f.equals(mainFolder) || f.equals(root))) {
            f = Modern.dimensionFolder(mainFolder, w);
        }
        return f;
    }

    /** Refuses anything that isn't one world's own folder inside the server directory. */
    private static void checkDeletable(Path f) {
        Path root = Bukkit.getWorldContainer().toPath().toAbsolutePath().normalize();
        Path mainFolder = Bukkit.getWorlds().get(0).getWorldFolder().toPath().toAbsolutePath().normalize();
        if (!f.startsWith(root) || f.equals(root) || mainFolder.startsWith(f) || f.getNameCount() <= root.getNameCount()) {
            throw new IllegalStateException("refusing to delete " + f);
        }
    }

    private static void deleteTree(Path f) throws IOException {
        // old servers still write chunks of an unloaded world for a moment (their file IO thread):
        // delete until the folder stays gone
        for (int attempt = 0; attempt < 10 && Files.exists(f); attempt++) {
            try (Stream<Path> walk = Files.walk(f)) {
                for (Path p : (Iterable<Path>) walk.sorted(Comparator.reverseOrder())::iterator) Files.deleteIfExists(p);
            } catch (IOException | java.io.UncheckedIOException e) {
                // something was written while walking: next round
            }
            try {
                Thread.sleep(attempt == 0 ? 500 : 250);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                break;
            }
        }
        if (Files.exists(f)) throw new IOException("could not delete " + f);
    }

    private static String message(JsonObject req, String fallback) {
        return req.has("message") && !req.get("message").isJsonNull() ? req.get("message").getAsString() : fallback;
    }

    private World world(JsonObject req) {
        World w = BukkitHandler.worldFor(req.get("dimension").getAsString());
        if (w == null) throw new IllegalArgumentException("unknown or unloaded world");
        return w;
    }

    private static void noFolia() {
        if (Sync.FOLIA) throw new IllegalStateException("Folia can't create or unload worlds while it runs");
    }

    // ---------------------------------------------------------------- requests

    JsonElement list() throws Exception {
        JsonObject saved = saved();
        return Sync.global(plugin, () -> {
            Path root = Bukkit.getWorldContainer().toPath().toAbsolutePath().normalize();
            JsonArray out = new JsonArray();
            for (World w : Bukkit.getWorlds()) {
                JsonObject o = new JsonObject();
                o.addProperty("name", w.getName());
                o.addProperty("dimension", BukkitHandler.dimension(w));
                o.addProperty("environment", w.getEnvironment().name().toLowerCase(Locale.ROOT));
                o.addProperty("seed", w.getSeed());
                o.addProperty("players", w.getPlayers().size());
                o.addProperty("main", isMain(w));
                o.addProperty("managed", saved.has(w.getName()));
                try {
                    o.addProperty("folder", root.relativize(folder(w)).toString().replace('\\', '/'));
                } catch (Exception ignored) {
                }
                if (w.getGenerator() != null) o.addProperty("generator", w.getGenerator().getClass().getName());
                out.add(o);
            }
            JsonObject r = new JsonObject();
            r.add("worlds", out);
            return r;
        });
    }

    JsonElement create(JsonObject req) throws Exception {
        noFolia();
        String name = req.get("name").getAsString();
        if (!name.matches("[a-z0-9_-]{1,32}")) throw new IllegalArgumentException("world names: a-z, 0-9, _ and -, up to 32 characters");
        JsonObject spec = req.getAsJsonObject("spec");
        return Sync.global(plugin, () -> {
            if (Bukkit.getWorld(name) != null) throw new IllegalArgumentException("a world named " + name + " exists");
            World w = Bukkit.createWorld(creator(name, spec));
            if (w == null) throw new IllegalStateException("the server didn't create the world");
            // writes level.dat now (old versions only do on the next save; the panel finds worlds by it)
            w.save();
            remember(name, spec);
            JsonObject r = new JsonObject();
            r.addProperty("dimension", BukkitHandler.dimension(w));
            r.addProperty("seed", w.getSeed());
            return r;
        });
    }

    /** Kicks everybody in the world and unloads it (without saving when it is about to go). */
    private Path unload(World w, String message, boolean save) throws Exception {
        if (isMain(w)) throw new IllegalStateException("the main world can't be unloaded while the server runs");
        Path folder = folder(w);
        Sync.global(plugin, () -> {
            for (Player p : w.getPlayers()) p.kickPlayer(message);
            if (!Bukkit.unloadWorld(w, save)) throw new IllegalStateException("the server refused to unload " + w.getName());
            return null;
        });
        return folder;
    }

    JsonElement unload(JsonObject req) throws Exception {
        noFolia();
        unload(world(req), message(req, "This world is being unloaded."), true);
        return new JsonObject();
    }

    JsonElement delete(JsonObject req) throws Exception {
        noFolia();
        World w = world(req);
        String name = w.getName();
        Path folder = folder(w);
        checkDeletable(folder);
        unload(w, message(req, "This world is being deleted."), false);
        deleteTree(folder);
        forget(name);
        plugin.getLogger().info("Deleted world " + name + " (" + folder + ")");
        return new JsonObject();
    }

    JsonElement recreate(JsonObject req) throws Exception {
        noFolia();
        World w = world(req);
        String name = w.getName();
        JsonObject spec = req.getAsJsonObject("spec").deepCopy();
        if (!spec.has("environment")) spec.addProperty("environment", w.getEnvironment().name());
        Path folder = folder(w);
        checkDeletable(folder);
        unload(w, message(req, "This world is being recreated."), false);
        deleteTree(folder);
        return Sync.global(plugin, () -> {
            World made = Bukkit.createWorld(creator(name, spec));
            if (made == null) throw new IllegalStateException("the server didn't create the world again");
            made.save();
            // extra worlds have to be loaded again on the next start; the main world's nether and end load anyway
            if (!name.equals(Bukkit.getWorlds().get(0).getName() + "_nether") && !name.equals(Bukkit.getWorlds().get(0).getName() + "_the_end")) {
                remember(name, spec);
            }
            JsonObject r = new JsonObject();
            r.addProperty("dimension", BukkitHandler.dimension(made));
            r.addProperty("seed", made.getSeed());
            return r;
        });
    }
}
