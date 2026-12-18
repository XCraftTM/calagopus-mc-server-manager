package dev.xcrafttm.mcmanager.common;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.lang.reflect.InvocationTargetException;
import java.net.ProtocolFamily;
import java.net.SocketAddress;
import java.net.StandardProtocolFamily;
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
 * {@code data} or {@code error} (with a {@code code} where the panel has to tell errors apart, see
 * {@link BridgeError}). A request may say how long the panel waits for it ({@code timeout_ms}, see
 * {@link Budget}).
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
    /** junixsocket: accept and read poll instead of blocking in native code, so stop() can wait for them. */
    private volatile boolean polling;
    private final Set<Thread> threads = ConcurrentHashMap.newKeySet();

    public BridgeServer(Path root, Logger logger, JsonObject hello, Handler handler) {
        this.path = root.resolve(SOCKET_NAME).toAbsolutePath();
        this.logger = logger;
        this.hello = hello;
        this.handler = handler;
    }

    public void start() throws IOException {
        Files.deleteIfExists(path);
        server = openUnix(path);
        // a thread blocked in junixsocket's native accept/read when the plugin unloads crashes the JVM
        polling = server.getClass().getName().startsWith("org.newsclub.");
        if (polling) server.configureBlocking(false);
        running = true;
        Thread accept = new Thread(this::acceptLoop, "CalagopusMcManager-bridge");
        accept.setDaemon(true);
        threads.add(accept);
        accept.start();
        logger.info("Panel bridge listening on " + SOCKET_NAME);
    }

    /** The JDK's unix sockets on Java 16+, junixsocket on older Java (1.8–1.16 servers often run Java 8). */
    private static ServerSocketChannel openUnix(Path path) throws IOException {
        Class<?> addressType;
        try {
            addressType = Class.forName("java.net.UnixDomainSocketAddress");
        } catch (ClassNotFoundException e) {
            // by name: builds that only run on Java 16+ (the helper mods) leave junixsocket out
            try {
                return (ServerSocketChannel) Class.forName("dev.xcrafttm.mcmanager.common.LegacyUnixSocket").getDeclaredMethod("open", Path.class).invoke(null, path);
            } catch (InvocationTargetException x) {
                if (x.getCause() instanceof IOException) throw (IOException) x.getCause();
                throw new IOException(x.getCause());
            } catch (ReflectiveOperationException | LinkageError x) {
                throw new IOException("unix sockets need Java 16+ or junixsocket", x);
            }
        }
        try {
            Object address = addressType.getMethod("of", Path.class).invoke(null, path);
            ProtocolFamily unix = StandardProtocolFamily.valueOf("UNIX");
            ServerSocketChannel s = (ServerSocketChannel) ServerSocketChannel.class.getMethod("open", ProtocolFamily.class).invoke(null, unix);
            s.bind((SocketAddress) address);
            return s;
        } catch (InvocationTargetException e) {
            if (e.getCause() instanceof IOException) throw (IOException) e.getCause();
            throw new IOException(e.getCause());
        } catch (ReflectiveOperationException e) {
            throw new IOException(e);
        }
    }

    public void stop() {
        running = false;
        // pollers notice `running` within a tick; wait for them before closing what they use
        if (polling) awaitThreads();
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
        awaitThreads();
        try {
            Files.deleteIfExists(path);
        } catch (IOException ignored) {
        }
    }

    private void awaitThreads() {
        long until = System.currentTimeMillis() + 2000;
        for (Thread t : threads) {
            if (t == Thread.currentThread()) continue;
            try {
                t.join(Math.max(1, until - System.currentTimeMillis()));
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                return;
            }
        }
    }

    private void acceptLoop() {
        try {
            while (running) {
                try {
                    SocketChannel client = server.accept();
                    if (client == null) {
                        // polling (junixsocket): nobody yet
                        Thread.sleep(100);
                        continue;
                    }
                    client.configureBlocking(true);
                    if (polling) client.socket().setSoTimeout(250);
                    clients.add(client);
                    Thread t = new Thread(() -> {
                        try {
                            serve(client);
                        } finally {
                            threads.remove(Thread.currentThread());
                        }
                    }, "CalagopusMcManager-client");
                    t.setDaemon(true);
                    threads.add(t);
                    t.start();
                } catch (IOException e) {
                    if (running) logger.log(Level.WARNING, "bridge accept failed", e);
                } catch (InterruptedException e) {
                    return;
                }
            }
        } finally {
            threads.remove(Thread.currentThread());
        }
    }

    private void serve(SocketChannel channel) {
        try (SocketChannel client = channel) {
            // Channels.newInputStream/newOutputStream share one lock between a blocked read and a
            // write (until Java 21), so a reply would wait for the panel's next request: read and
            // write the channel directly instead (junixsocket: the socket's own streams)
            java.io.InputStream input;
            OutputStream out;
            try {
                java.net.Socket socket = client.socket();
                input = socket.getInputStream();
                out = socket.getOutputStream();
            } catch (UnsupportedOperationException e) {
                input = inputOf(client);
                out = outputOf(client);
            }
            final OutputStream output = out;
            Object writeLock = new Object();
            JsonObject greeting = new JsonObject();
            greeting.add("hello", hello);
            write(out, writeLock, greeting);

            BufferedReader in = new BufferedReader(new InputStreamReader(input, StandardCharsets.UTF_8), 65536);
            String line;
            while (running && (line = readLine(in, this)) != null) {
                if (line.trim().isEmpty()) continue;
                final String raw = line;
                workers.submit(() -> {
                    JsonObject response = new JsonObject();
                    try {
                        JsonObject request = Json.parse(raw).getAsJsonObject();
                        if (request.has("id")) response.add("id", request.get("id"));
                        String type = request.has("type") ? request.get("type").getAsString() : "";
                        JsonElement data;
                        // how long this request may wait for the server thread (the panel's `timeout_ms`)
                        Budget.begin(request);
                        try {
                            data = handler.handle(type, request);
                        } finally {
                            Budget.end();
                        }
                        response.addProperty("ok", true);
                        if (data != null) response.add("data", data);
                    } catch (Throwable e) {
                        response.addProperty("ok", false);
                        String message = e.getMessage() != null ? e.getMessage() : e.getClass().getSimpleName();
                        if (!(e instanceof IllegalArgumentException || e instanceof IllegalStateException)) {
                            logger.log(Level.WARNING, "bridge request failed", e);
                        }
                        response.addProperty("error", message);
                        if (e instanceof BridgeError) response.addProperty("code", ((BridgeError) e).code);
                    }
                    try {
                        write(output, writeLock, response);
                    } catch (IOException ignored) {
                        // the panel went away
                    } catch (Throwable e) {
                        // the answer couldn't be serialized: say so instead of leaving the panel waiting
                        logger.log(Level.WARNING, "bridge response failed", e);
                        JsonObject error = new JsonObject();
                        if (response.has("id")) error.add("id", response.get("id"));
                        error.addProperty("ok", false);
                        error.addProperty("error", "response failed: " + e);
                        try {
                            write(output, writeLock, error);
                        } catch (Throwable ignored) {
                        }
                    }
                });
            }
        } catch (IOException ignored) {
        } finally {
            clients.remove(channel);
        }
    }

    private static java.io.InputStream inputOf(SocketChannel channel) {
        return new java.io.InputStream() {
            @Override
            public int read() throws IOException {
                byte[] one = new byte[1];
                return read(one, 0, 1) < 0 ? -1 : one[0] & 0xff;
            }

            @Override
            public int read(byte[] b, int off, int len) throws IOException {
                if (len == 0) return 0;
                int n = channel.read(java.nio.ByteBuffer.wrap(b, off, len));
                return n;
            }
        };
    }

    private static OutputStream outputOf(SocketChannel channel) {
        return new OutputStream() {
            @Override
            public void write(int b) throws IOException {
                write(new byte[] {(byte) b}, 0, 1);
            }

            @Override
            public void write(byte[] b, int off, int len) throws IOException {
                java.nio.ByteBuffer buf = java.nio.ByteBuffer.wrap(b, off, len);
                while (buf.hasRemaining()) channel.write(buf);
            }
        };
    }

    private static String readLine(BufferedReader in, BridgeServer bridge) throws IOException {
        StringBuilder sb = new StringBuilder();
        int c;
        while ((c = read(in, bridge)) != -1) {
            if (c == '\n') return sb.toString();
            sb.append((char) c);
            if (sb.length() > MAX_LINE) throw new IOException("line too long");
        }
        return sb.length() > 0 ? sb.toString() : null;
    }

    /** One character; with a read timeout (polling) the wait just continues while the bridge runs. */
    private static int read(BufferedReader in, BridgeServer bridge) throws IOException {
        while (true) {
            try {
                return in.read();
            } catch (java.net.SocketTimeoutException e) {
                if (!bridge.running) return -1;
            }
        }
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
