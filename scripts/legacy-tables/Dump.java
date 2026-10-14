import com.google.gson.*;
import com.mojang.serialization.Dynamic;
import com.mojang.serialization.JsonOps;
import java.lang.reflect.*;
import java.util.*;

/** Dumps the game's legacy → flattened tables (1.8–1.12 → 1.13) as JSON. */
public class Dump {
    static Object field(String cls, String name) throws Exception {
        Field f = Class.forName("net.minecraft.util.datafix.fixes." + cls).getDeclaredField(name);
        f.setAccessible(true);
        return f.get(null);
    }

    static JsonElement json(Object o) {
        if (o == null) return JsonNull.INSTANCE;
        if (o instanceof Dynamic<?> d) return d.convert(JsonOps.INSTANCE).getValue();
        if (o instanceof Map<?, ?> m) {
            JsonObject j = new JsonObject();
            for (Map.Entry<?, ?> e : new TreeMap<Object, Object>(m).entrySet()) j.add(String.valueOf(e.getKey()), json(e.getValue()));
            return j;
        }
        if (o instanceof Collection<?> c) {
            JsonArray a = new JsonArray();
            List<Object> sorted = new ArrayList<>(c);
            sorted.sort(Comparator.comparing(String::valueOf));
            for (Object x : sorted) a.add(json(x));
            return a;
        }
        if (o.getClass().isArray()) {
            JsonArray a = new JsonArray();
            for (int i = 0; i < Array.getLength(o); i++) a.add(json(Array.get(o, i)));
            return a;
        }
        if (o instanceof Number n) return new JsonPrimitive(n);
        return new JsonPrimitive(String.valueOf(o));
    }

    public static void main(String[] args) throws Exception {
        JsonObject out = new JsonObject();
        out.add("blocks", json(field("BlockStateData", "MAP")));
        out.add("block_defaults", json(field("BlockStateData", "BLOCK_DEFAULTS")));
        out.add("block_ids_by_old_name", json(field("BlockStateData", "ID_BY_OLD_NAME")));
        out.add("items", json(field("ItemStackTheFlatteningFix", "MAP")));
        out.add("item_damage_ids", json(field("ItemStackTheFlatteningFix", "DAMAGE_IDS")));
        out.add("item_numeric_ids", json(field("ItemIdFix", "ITEM_NAMES")));
        out.add("potions", json(field("ItemPotionFix", "POTIONS")));
        out.add("spawn_egg_entities", json(field("ItemSpawnEggFix", "ID_TO_ENTITY")));
        out.add("spawn_egg_items", json(field("ItemStackSpawnEggFix", "MAP")));
        out.add("enchantments", json(field("ItemStackEnchantmentNamesFix", "MAP")));
        out.add("entity_ids", json(field("EntityIdFix", "ID_MAP")));
        out.add("stats_skip", json(field("StatsCounterFix", "SKIP")));
        out.add("stats_custom", json(field("StatsCounterFix", "CUSTOM_MAP")));
        out.add("stats_item_keys", json(field("StatsCounterFix", "ITEM_KEYS")));
        out.add("stats_entity_keys", json(field("StatsCounterFix", "ENTITY_KEYS")));
        out.add("stats_entities", json(field("StatsCounterFix", "ENTITIES")));
        System.out.println(new GsonBuilder().disableHtmlEscaping().create().toJson(out));
    }
}
