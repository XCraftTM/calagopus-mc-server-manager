import com.google.gson.*;
import com.mojang.datafixers.DataFixer;
import com.mojang.serialization.Dynamic;
import com.mojang.serialization.JsonOps;
import net.minecraft.util.datafix.DataFixers;
import net.minecraft.util.datafix.fixes.References;
import java.nio.file.*;
import java.util.*;

/** Runs the legacy tables through the game's data fixer up to 1.13.2 (data version 1631). */
public class Fix {
    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        JsonObject in = JsonParser.parseString(Files.readString(Path.of("legacy.json"))).getAsJsonObject();
        DataFixer df = DataFixers.getDataFixer();
        int to = Integer.parseInt(args[0]);
        // every legacy item (id + damage) → item id at `to`
        Set<String> keys = new TreeSet<>(in.getAsJsonObject("items").keySet());
        for (JsonElement e : in.getAsJsonObject("item_numeric_ids").asMap().values()) keys.add(e.getAsString() + ".0");
        JsonObject items = new JsonObject();
        for (String key : keys) {
            int dot = key.lastIndexOf('.');
            JsonObject stack = new JsonObject();
            stack.addProperty("id", key.substring(0, dot));
            stack.addProperty("Count", 1);
            stack.addProperty("Damage", Integer.parseInt(key.substring(dot + 1)));
            Dynamic<JsonElement> out = df.update(References.ITEM_STACK, new Dynamic<>(JsonOps.INSTANCE, stack), 99, to);
            items.addProperty(key, out.get("id").asString(""));
        }
        // block states (1.13 snapshot form) → `to`
        JsonArray blocks = new JsonArray();
        for (JsonElement s : in.getAsJsonArray("blocks")) {
            Dynamic<JsonElement> out = df.update(References.BLOCK_STATE, new Dynamic<>(JsonOps.INSTANCE, s), 1451, to);
            blocks.add(out.getValue());
        }
        JsonArray defaults = new JsonArray();
        for (JsonElement s : in.getAsJsonArray("block_defaults")) {
            defaults.add(df.update(References.BLOCK_STATE, new Dynamic<>(JsonOps.INSTANCE, s), 1451, to).getValue());
        }
        // potion names, spawn eggs, entities as `to` knows them
        JsonObject spawnEggs = new JsonObject();
        for (Map.Entry<String, JsonElement> e : in.getAsJsonObject("spawn_egg_items").entrySet()) {
            JsonObject stack = new JsonObject();
            stack.addProperty("id", e.getValue().getAsString());
            stack.addProperty("Count", 1);
            spawnEggs.addProperty(e.getKey(), df.update(References.ITEM_STACK, new Dynamic<>(JsonOps.INSTANCE, stack), 1451, to).get("id").asString(""));
        }
        in.add("items", items);
        in.add("blocks", blocks);
        in.add("block_defaults", defaults);
        in.add("spawn_egg_items", spawnEggs);
        in.remove("block_ids_by_old_name");
        in.addProperty("data_version", to);
        System.out.println(new GsonBuilder().disableHtmlEscaping().create().toJson(in));
    }
}
