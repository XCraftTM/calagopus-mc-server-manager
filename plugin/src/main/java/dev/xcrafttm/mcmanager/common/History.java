package dev.xcrafttm.mcmanager.common;

import com.google.gson.JsonObject;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.logging.Level;
import java.util.logging.Logger;

/**
 * Per-player event log ({@code history/<uuid>.jsonl}): joins, quits, deaths, kills, advancements, ...
 * The panel reads these files directly, so history stays available while the server is stopped.
 */
public final class History {
    private static final long MAX_BYTES = 512 * 1024;

    private final Path dir;
    private final Logger logger;
    private final ExecutorService io = Executors.newSingleThreadExecutor(r -> {
        Thread t = new Thread(r, "CalagopusMcManager-history");
        t.setDaemon(true);
        return t;
    });

    public History(Path dataFolder, Logger logger) {
        this.dir = dataFolder.resolve("history");
        this.logger = logger;
    }

    public void record(UUID player, String type, JsonObject data) {
        JsonObject event = data != null ? Json.copy(data) : new JsonObject();
        event.addProperty("t", System.currentTimeMillis());
        event.addProperty("type", type);
        String line = event + "\n";
        io.submit(() -> {
            try {
                Files.createDirectories(dir);
                Path file = dir.resolve(player + ".jsonl");
                Files.write(file, line.getBytes(StandardCharsets.UTF_8), StandardOpenOption.CREATE, StandardOpenOption.APPEND);
                if (Files.size(file) > MAX_BYTES) {
                    List<String> lines = Files.readAllLines(file, StandardCharsets.UTF_8);
                    List<String> keep = lines.subList(lines.size() / 2, lines.size());
                    // the panel reads this file while the server runs: replace it in one step
                    AtomicFile.write(file, (String.join("\n", keep) + "\n").getBytes(StandardCharsets.UTF_8));
                }
            } catch (IOException e) {
                logger.log(Level.FINE, "could not write history", e);
            }
        });
    }

    public void close() {
        io.shutdown();
    }
}
