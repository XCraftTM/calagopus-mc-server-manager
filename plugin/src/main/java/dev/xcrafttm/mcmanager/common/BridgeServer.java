package dev.xcrafttm.mcmanager.common;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.StandardProtocolFamily;
import java.net.UnixDomainSocketAddress;
import java.nio.channels.Channels;
import java.nio.channels.ServerSocketChannel;
import java.nio.channels.SocketChannel;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.logging.Level;
import java.util.logging.Logger;

/**
 * Listens on a unix domain socket in the server's root folder. The Calagopus panel connects to it
 * through a Wings socket tunnel, so nothing has to be exposed on the network and no credentials
 * are needed: only the panel (via Wings) and processes inside the container can reach the file.
 *
 * <p>Protocol: one JSON object per line. The server greets with {@code {"hello": {...}}}, requests
 * carry {@code id} and {@code type}, responses echo the {@code id} with {@code ok} and either
 * {@code data} or {@code error}.
 */
public final class BridgeServer {
    public static final int PROTOCOL = 1;
    public static final String SOCKET_NAME = ".mcmanager.sock";
    private static final int MAX_LINE = 8 * 1024 * 1024;

    public interface Handler {
        JsonElement handle(String type, JsonObject request) throws Exception;
    }

    private final Path path;
    private final Logger logger;
    private final Handler handler;
    private final JsonObject hello;
    private final ExecutorService workers = Executors.newFixedThreadPool(4, r -> {
        Thread t = new Thread(r, "CalagopusMcManager-worker");
        t.setDaemon(true);
        return t;
    });
    private final Set<SocketChannel> clients = ConcurrentHashMap.newKeySet();
    private volatile ServerSocketChannel server;
    private volatile boolean running;

    public BridgeServer(Path root, Logger logger, JsonObject hello, Handler handler) {
        this.path = root.resolve(SOCKET_NAME).toAbsolutePath();
        this.logger = logger;
        this.hello = hello;
        this.handler = handler;
    }

    public void start() throws IOException {
        Files.deleteIfExists(path);
        server = ServerSocketChannel.open(StandardProtocolFamily.UNIX);
        server.bind(UnixDomainSocketAddress.of(path));
        running = true;
        Thread accept = new Thread(this::acceptLoop, "CalagopusMcManager-bridge");
        accept.setDaemon(true);
        accept.start();
        logger.info("Panel bridge listening on " + SOCKET_NAME);
    }

    public void stop() {
        running = false;
        try {
            if (server != null) server.close();
        } catch (IOException ignored) {
        }
        for (SocketChannel c : clients) {
            try {
                c.close();
            } catch (IOException ignored) {
            }
        }
        workers.shutdownNow();
        try {
            Files.deleteIfExists(path);
        } catch (IOException ignored) {
        }
    }

    private void acceptLoop() {
        while (running) {
            try {
                SocketChannel client = server.accept();
                clients.add(client);
                Thread t = new Thread(() -> serve(client), "CalagopusMcManager-client");
                t.setDaemon(true);
                t.start();
            } catch (IOException e) {
                if (running) logger.log(Level.WARNING, "bridge accept failed", e);
            }
        }
    }

    private void serve(SocketChannel client) {
        try (client) {
            OutputStream out = Channels.newOutputStream(client);
            Object writeLock = new Object();
            JsonObject greeting = new JsonObject();
            greeting.add("hello", hello);
            write(out, writeLock, greeting);

            BufferedReader in = new BufferedReader(new InputStreamReader(Channels.newInputStream(client), StandardCharsets.UTF_8), 65536);
            String line;
            while (running && (line = readLine(in)) != null) {
                if (line.isBlank()) continue;
                final String raw = line;
                workers.submit(() -> {
                    JsonObject response = new JsonObject();
                    try {
                        JsonObject request = JsonParser.parseString(raw).getAsJsonObject();
                        if (request.has("id")) response.add("id", request.get("id"));
                        String type = request.has("type") ? request.get("type").getAsString() : "";
                        JsonElement data = handler.handle(type, request);
                        response.addProperty("ok", true);
                        if (data != null) response.add("data", data);
                    } catch (Throwable e) {
                        response.addProperty("ok", false);
                        String message = e.getMessage() != null ? e.getMessage() : e.getClass().getSimpleName();
                        if (!(e instanceof IllegalArgumentException || e instanceof IllegalStateException)) {
                            logger.log(Level.WARNING, "bridge request failed", e);
                        }
                        response.addProperty("error", message);
                    }
                    try {
                        write(out, writeLock, response);
                    } catch (IOException ignored) {
                    }
                });
            }
        } catch (IOException ignored) {
        } finally {
            clients.remove(client);
        }
    }

    private static String readLine(BufferedReader in) throws IOException {
        StringBuilder sb = new StringBuilder();
        int c;
        while ((c = in.read()) != -1) {
            if (c == '\n') return sb.toString();
            sb.append((char) c);
            if (sb.length() > MAX_LINE) throw new IOException("line too long");
        }
        return sb.length() > 0 ? sb.toString() : null;
    }

    private static void write(OutputStream out, Object lock, JsonObject obj) throws IOException {
        byte[] bytes = (obj.toString() + "\n").getBytes(StandardCharsets.UTF_8);
        synchronized (lock) {
            out.write(bytes);
            out.flush();
        }
    }

    /** Hex SHA-256 of a file (the plugin's own jar, so the panel can tell builds apart). */
    public static String sha256(java.nio.file.Path file) {
        try {
            java.security.MessageDigest md = java.security.MessageDigest.getInstance("SHA-256");
            byte[] hash = md.digest(java.nio.file.Files.readAllBytes(file));
            StringBuilder sb = new StringBuilder();
            for (byte b : hash) sb.append(String.format("%02x", b));
            return sb.toString();
        } catch (Exception e) {
            return null;
        }
    }
}
