package dev.xcrafttm.mcmanager.common;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.util.ArrayDeque;
import java.util.UUID;

/**
 * The last chat messages (players and panel users) for the panel's chat view. Kept in memory only;
 * the panel falls back to the server log for older messages.
 */
public final class ChatLog {
    private static final int MAX = 500;

    private final ArrayDeque<JsonObject> messages = new ArrayDeque<>();
    /**
     * Ids only grow, also across restarts: the panel asks for "everything after id n", and ids that
     * started at 1 again would hide every message until the old count was passed.
     */
    private long nextId = System.currentTimeMillis();

    public synchronized void add(String kind, UUID uuid, String name, String message) {
        add(kind, uuid, name, message, null);
    }

    /** `component`: the formatted message as a text component (panel messages with colours). */
    public synchronized void add(String kind, UUID uuid, String name, String message, JsonElement component) {
        add(kind, uuid, name, message, component, null, null);
    }

    /**
     * Private messages: `private_out` (a panel user to `target`) and `private_in` (a player's reply,
     * `uuid` is the player).
     */
    public synchronized void add(String kind, UUID uuid, String name, String message, JsonElement component, UUID target, String targetName) {
        JsonObject m = new JsonObject();
        m.addProperty("id", nextId++);
        m.addProperty("t", System.currentTimeMillis());
        m.addProperty("kind", kind);
        if (uuid != null) m.addProperty("uuid", uuid.toString());
        m.addProperty("name", name);
        m.addProperty("message", message);
        if (component != null) m.add("component", Json.copy(component));
        if (target != null) m.addProperty("target", target.toString());
        if (targetName != null) m.addProperty("target_name", targetName);
        messages.addLast(m);
        while (messages.size() > MAX) messages.removeFirst();
    }

    /** Messages after `since` (0: everything kept). */
    public synchronized JsonObject since(long since) {
        JsonArray out = new JsonArray();
        for (JsonObject m : messages) {
            if (m.get("id").getAsLong() > since) out.add(Json.copy(m));
        }
        JsonObject r = new JsonObject();
        r.add("messages", out);
        r.addProperty("last", nextId - 1);
        return r;
    }
}
