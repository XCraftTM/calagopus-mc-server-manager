package dev.xcrafttm.mcmanager.common;

import com.google.gson.JsonObject;

/**
 * How long the request handled on this thread may wait for the server's main thread, counted from
 * the moment the request arrived. The panel says how long it waits for the answer
 * ({@code timeout_ms}); the helper answers half a second earlier, so the panel never gives up on
 * work that then still runs. Without the field the time is {@link #DEFAULT_MS}, below the panel's
 * default of 10 s.
 */
public final class Budget {
    public static final long DEFAULT_MS = 8000;
    private static final long MIN_MS = 1000, MAX_MS = 120_000, MARGIN_MS = 500;
    /** [deadline, length] of the request this thread handles. */
    private static final ThreadLocal<long[]> CURRENT = new ThreadLocal<>();

    private Budget() {
    }

    /** Called by the bridge before a request is handled (on the thread that handles it). */
    public static void begin(JsonObject request) {
        long length = DEFAULT_MS;
        try {
            if (request != null && request.has("timeout_ms") && request.get("timeout_ms").isJsonPrimitive()) {
                length = Math.max(MIN_MS, Math.min(MAX_MS, request.get("timeout_ms").getAsLong() - MARGIN_MS));
            }
        } catch (RuntimeException ignored) {
            // not a number: the default
        }
        CURRENT.set(new long[] {System.currentTimeMillis() + length, length});
    }

    public static void end() {
        CURRENT.remove();
    }

    /** Milliseconds the next wait may take: what is left of the request's time (the default on any other thread). */
    public static long remainingMs() {
        long[] b = CURRENT.get();
        if (b == null) return DEFAULT_MS;
        return Math.max(1, b[0] - System.currentTimeMillis());
    }

    /**
     * Starts the request's time again. For the second half of work that must not stop in the
     * middle (a world was deleted and now has to be created again).
     */
    public static void renew() {
        long[] b = CURRENT.get();
        if (b != null) b[0] = System.currentTimeMillis() + b[1];
    }
}
