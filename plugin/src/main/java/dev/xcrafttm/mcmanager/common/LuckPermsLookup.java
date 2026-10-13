package dev.xcrafttm.mcmanager.common;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;

/**
 * Players' LuckPerms ranks (primary group, its display name and the prefix the chat would use),
 * through LuckPerms' API by reflection, so the helper runs without LuckPerms installed. The same
 * API exists on Bukkit, Velocity, Fabric and (Neo)Forge.
 */
public final class LuckPermsLookup {
    private static final int MAX = 500;

    private LuckPermsLookup() {
    }

    private static Class<?> type(String name, ClassLoader loader) throws ClassNotFoundException {
        try {
            return Class.forName(name, true, loader);
        } catch (ClassNotFoundException e) {
            ClassLoader context = Thread.currentThread().getContextClassLoader();
            if (context == null || context == loader) throw e;
            return Class.forName(name, true, context);
        }
    }

    /** {"available": false} without LuckPerms, else {"available": true, "users": {uuid: {...}}}. */
    public static JsonObject lookup(JsonArray uuids, ClassLoader loader) {
        JsonObject out = new JsonObject();
        Object lp;
        Class<?> lpType, userManagerType, userType, cachedDataType, metaType, groupManagerType, groupType;
        try {
            lpType = type("net.luckperms.api.LuckPerms", loader);
            lp = type("net.luckperms.api.LuckPermsProvider", loader).getMethod("get").invoke(null);
            userManagerType = type("net.luckperms.api.model.user.UserManager", loader);
            userType = type("net.luckperms.api.model.user.User", loader);
            cachedDataType = type("net.luckperms.api.cacheddata.CachedDataManager", loader);
            metaType = type("net.luckperms.api.cacheddata.CachedMetaData", loader);
            groupManagerType = type("net.luckperms.api.model.group.GroupManager", loader);
            groupType = type("net.luckperms.api.model.group.Group", loader);
        } catch (Throwable e) {
            out.addProperty("available", false);
            return out;
        }
        out.addProperty("available", true);
        JsonObject users = new JsonObject();
        out.add("users", users);
        try {
            Object userManager = lpType.getMethod("getUserManager").invoke(lp);
            Object groupManager = lpType.getMethod("getGroupManager").invoke(lp);
            Method getUser = userManagerType.getMethod("getUser", UUID.class);
            Method loadUser = userManagerType.getMethod("loadUser", UUID.class);
            Method cleanupUser = userManagerType.getMethod("cleanupUser", userType);
            Method primaryGroup = userType.getMethod("getPrimaryGroup");
            Method cachedData = userType.getMethod("getCachedData");
            Method metaData = cachedDataType.getMethod("getMetaData");
            Method prefix = metaType.getMethod("getPrefix");
            Method getGroup = groupManagerType.getMethod("getGroup", String.class);
            Method displayName = groupType.getMethod("getDisplayName");

            // online players are in memory; the others are loaded (and let go again afterwards)
            Map<UUID, Object> found = new LinkedHashMap<>();
            Map<UUID, CompletableFuture<?>> loading = new LinkedHashMap<>();
            int n = 0;
            for (JsonElement e : uuids) {
                if (n++ >= MAX) break;
                UUID uuid;
                try {
                    uuid = UUID.fromString(e.getAsString());
                } catch (Exception ignored) {
                    continue;
                }
                Object user = getUser.invoke(userManager, uuid);
                if (user != null) found.put(uuid, user);
                else loading.put(uuid, (CompletableFuture<?>) loadUser.invoke(userManager, uuid));
            }
            List<Object> loaded = new ArrayList<>();
            if (!loading.isEmpty()) {
                try {
                    CompletableFuture.allOf(loading.values().toArray(new CompletableFuture[0])).get(4, TimeUnit.SECONDS);
                } catch (Exception ignored) {
                    // whatever finished in time
                }
                for (Map.Entry<UUID, CompletableFuture<?>> e : loading.entrySet()) {
                    Object user = e.getValue().getNow(null);
                    if (user != null) {
                        found.put(e.getKey(), user);
                        loaded.add(user);
                    }
                }
            }
            for (Map.Entry<UUID, Object> e : found.entrySet()) {
                Object user = e.getValue();
                JsonObject o = new JsonObject();
                String group = (String) primaryGroup.invoke(user);
                o.addProperty("group", group);
                Object meta = metaData.invoke(cachedData.invoke(user));
                Object p = prefix.invoke(meta);
                if (p != null) o.addProperty("prefix", p.toString());
                if (group != null) {
                    Object g = getGroup.invoke(groupManager, group);
                    Object display = g != null ? displayName.invoke(g) : null;
                    if (display != null) o.addProperty("display", display.toString());
                }
                users.add(e.getKey().toString(), o);
            }
            for (Object user : loaded) {
                try {
                    cleanupUser.invoke(userManager, user);
                } catch (Throwable ignored) {
                }
            }
        } catch (Throwable e) {
            out.addProperty("error", String.valueOf(e.getCause() != null ? e.getCause() : e));
        }
        return out;
    }
}
