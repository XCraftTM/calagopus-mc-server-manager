package dev.xcrafttm.mcmanager.common;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.logging.Level;
import java.util.logging.Logger;

/** Frozen and muted players, persisted in {@code state.json}. */
public final class ModerationState {
    private final Path file;
    private final Logger logger;
    private final Set<UUID> frozen = ConcurrentHashMap.newKeySet();
    private final Map<UUID, Long> muted = new ConcurrentHashMap<>();

    public ModerationState(Path dataFolder, Logger logger) {
        this.file = dataFolder.resolve("state.json");
        this.logger = logger;
        load();
    }

    private void load() {
        try {
            if (!Files.exists(file)) return;
            JsonObject o = JsonParser.parseString(new String(Files.readAllBytes(file), StandardCharsets.UTF_8)).getAsJsonObject();
            if (o.has("frozen")) o.getAsJsonArray("frozen").forEach(e -> frozen.add(UUID.fromString(e.getAsString())));
            if (o.has("muted")) o.getAsJsonObject("muted").entrySet().forEach(e -> muted.put(UUID.fromString(e.getKey()), e.getValue().getAsLong()));
        } catch (Exception e) {
            logger.log(Level.WARNING, "could not read state.json", e);
        }
    }

    public synchronized void save() {
        try {
            JsonObject o = new JsonObject();
            com.google.gson.JsonArray f = new com.google.gson.JsonArray();
            frozen.forEach(u -> f.add(u.toString()));
            o.add("frozen", f);
            JsonObject m = new JsonObject();
            muted.forEach((u, until) -> m.addProperty(u.toString(), until));
            o.add("muted", m);
            Files.createDirectories(file.getParent());
            Files.write(file, o.toString().getBytes(StandardCharsets.UTF_8));
        } catch (IOException e) {
            logger.log(Level.WARNING, "could not write state.json", e);
        }
    }

    public boolean isFrozen(UUID u) {
        return frozen.contains(u);
    }

    public void setFrozen(UUID u, boolean value) {
        if (value) frozen.add(u);
        else frozen.remove(u);
        save();
    }

    public boolean isMuted(UUID u) {
        Long until = muted.get(u);
        if (until == null) return false;
        if (until < System.currentTimeMillis()) {
            muted.remove(u);
            return false;
        }
        return true;
    }

    public long mutedUntil(UUID u) {
        return muted.getOrDefault(u, 0L);
    }

    public void setMuted(UUID u, long until) {
        if (until <= System.currentTimeMillis()) muted.remove(u);
        else muted.put(u, until);
        save();
    }
}
