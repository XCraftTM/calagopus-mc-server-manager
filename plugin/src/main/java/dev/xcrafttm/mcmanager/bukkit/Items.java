package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import de.tr7zw.changeme.nbtapi.NBT;
import de.tr7zw.changeme.nbtapi.iface.ReadWriteNBT;
import dev.xcrafttm.mcmanager.bukkit.modern.Modern;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.ItemMeta;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.lang.reflect.Method;
import java.util.Base64;

/**
 * Item stacks ⇄ JSON. The full NBT (gzipped, base64) goes both ways: through Paper's
 * {@code serializeAsBytes}/{@code deserializeBytes} where it exists, otherwise through
 * Item-NBT-API (Spigot and every version down to 1.8.8). As a last resort the item is described
 * by its id plus the component (or legacy NBT) string.
 */
final class Items {
    private static final boolean PAPER_BYTES = hasMethod(ItemStack.class, "serializeAsBytes");
    /** null until the first use; false only when Item-NBT-API itself doesn't work on this server. */
    private static volatile Boolean nbtApi;
    private static volatile boolean failureLogged;
    private static final Method COMPONENT_STRING = method(ItemMeta.class, "getAsComponentString");
    private static final Method META_STRING = method(ItemMeta.class, "getAsString");
    private static final Method CREATE_FROM_STRING = method(Bukkit.getItemFactory().getClass(), "createItemStack", String.class);

    private Items() {
    }

    private static boolean hasMethod(Class<?> c, String name, Class<?>... args) {
        return method(c, name, args) != null;
    }

    private static Method method(Class<?> c, String name, Class<?>... args) {
        try {
            return c.getMethod(name, args);
        } catch (NoSuchMethodException e) {
            return null;
        }
    }

    /**
     * Whether Item-NBT-API works here at all, tried once with a plain item. One item it can't read
     * later says nothing about the API: that item falls back to its id, the others keep their NBT.
     */
    private static boolean nbtApi() {
        Boolean known = nbtApi;
        if (known != null) return known;
        synchronized (Items.class) {
            if (nbtApi != null) return nbtApi;
            boolean works;
            try {
                works = NBT.itemStackToNBT(new ItemStack(Material.STONE)) != null;
            } catch (Throwable e) {
                works = false;
                Bukkit.getLogger().log(java.util.logging.Level.WARNING, "[CalagopusMcManager] Item-NBT-API does not work on this server; items are described by their id only.", e);
            }
            nbtApi = works;
            return works;
        }
    }

    private static void logFailure(String what, ItemStack item, Throwable e) {
        if (failureLogged) return;
        failureLogged = true;
        Bukkit.getLogger().log(java.util.logging.Level.WARNING, "[CalagopusMcManager] Could not " + what + " the NBT of an item"
                + (item != null ? " (" + item.getType() + ")" : "") + "; it is handled by its id instead. Further failures are not logged.", e);
    }

    static boolean isEmpty(ItemStack item) {
        return item == null || item.getType() == Material.AIR || item.getAmount() <= 0 || item.getType().name().endsWith("_AIR");
    }

    static JsonObject toJson(ItemStack item, Integer slot) {
        if (isEmpty(item)) return null;
        JsonObject o = new JsonObject();
        if (slot != null) o.addProperty("slot", slot);
        o.addProperty("count", item.getAmount());
        byte[] nbt = null;
        if (PAPER_BYTES) {
            try {
                nbt = Modern.itemBytes(item);
            } catch (Throwable ignored) {
            }
        }
        if (nbt == null && nbtApi()) {
            try {
                ReadWriteNBT tag = NBT.itemStackToNBT(item);
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                tag.writeCompound(out);
                nbt = out.toByteArray();
            } catch (Throwable e) {
                logFailure("read", item, e);
            }
        }
        if (nbt != null) {
            o.addProperty("nbt", Base64.getEncoder().encodeToString(nbt));
            return o;
        }
        String id;
        try {
            id = Modern.materialKey(item);
        } catch (Throwable e) {
            id = "minecraft:" + item.getType().name().toLowerCase(java.util.Locale.ROOT);
        }
        String extra = "";
        if (item.hasItemMeta()) {
            try {
                ItemMeta meta = item.getItemMeta();
                if (COMPONENT_STRING != null) extra = (String) COMPONENT_STRING.invoke(meta);
                else if (META_STRING != null) extra = (String) META_STRING.invoke(meta);
            } catch (Throwable ignored) {
            }
        }
        if (extra == null || extra.equals("{}") || extra.equals("[]")) extra = "";
        o.addProperty("item", id + extra);
        return o;
    }

    static ItemStack fromJson(JsonElement el) {
        if (el == null || el.isJsonNull()) return null;
        JsonObject o = el.getAsJsonObject();
        int count = o.has("count") ? o.get("count").getAsInt() : 1;
        if (o.has("nbt")) {
            byte[] bytes = Base64.getDecoder().decode(o.get("nbt").getAsString());
            if (PAPER_BYTES) {
                try {
                    return Modern.itemFromBytes(bytes);
                } catch (Throwable ignored) {
                    // try the next way
                }
            }
            if (nbtApi()) {
                try {
                    ItemStack stack = NBT.itemStackFromNBT(NBT.readNBT(new ByteArrayInputStream(bytes)));
                    if (stack != null) return stack;
                } catch (Throwable e) {
                    // fall back to the command string
                    logFailure("apply", null, e);
                }
            }
        }
        if (!o.has("item")) throw new IllegalArgumentException("item has no data");
        String spec = o.get("item").getAsString();
        if (CREATE_FROM_STRING != null) {
            try {
                ItemStack stack = (ItemStack) CREATE_FROM_STRING.invoke(Bukkit.getItemFactory(), spec);
                stack.setAmount(count);
                return stack;
            } catch (Throwable ignored) {
            }
        }
        // last resort: id only
        String id = spec.split("[\\[{]", 2)[0];
        Material material = Material.matchMaterial(id);
        if (material == null) material = Material.matchMaterial(id.replaceFirst("^minecraft:", ""));
        if (material == null) throw new IllegalArgumentException("unknown item " + id);
        return new ItemStack(material, count);
    }
}
