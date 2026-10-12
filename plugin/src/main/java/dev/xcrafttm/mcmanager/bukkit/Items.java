package dev.xcrafttm.mcmanager.bukkit;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.ItemMeta;

import java.lang.reflect.Method;
import java.util.Base64;

/**
 * Item stacks ⇄ JSON. On Paper (and forks) the full NBT is transferred with
 * {@code serializeAsBytes}/{@code deserializeBytes}; on plain Spigot the item is described by its
 * id plus the component (or legacy NBT) string.
 */
final class Items {
    private static final boolean PAPER_BYTES = hasMethod(ItemStack.class, "serializeAsBytes");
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

    static boolean isEmpty(ItemStack item) {
        return item == null || item.getType() == Material.AIR || item.getAmount() <= 0 || item.getType().name().endsWith("_AIR");
    }

    static JsonObject toJson(ItemStack item, Integer slot) {
        if (isEmpty(item)) return null;
        JsonObject o = new JsonObject();
        if (slot != null) o.addProperty("slot", slot);
        o.addProperty("count", item.getAmount());
        if (PAPER_BYTES) {
            try {
                o.addProperty("nbt", Base64.getEncoder().encodeToString(item.serializeAsBytes()));
                return o;
            } catch (Throwable ignored) {
                // fall through to the string form
            }
        }
        String id = item.getType().getKey().toString();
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
        if (PAPER_BYTES && o.has("nbt")) {
            try {
                return ItemStack.deserializeBytes(Base64.getDecoder().decode(o.get("nbt").getAsString()));
            } catch (Throwable ignored) {
                // fall back to the command string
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
        if (material == null) throw new IllegalArgumentException("unknown item " + id);
        return new ItemStack(material, count);
    }
}
