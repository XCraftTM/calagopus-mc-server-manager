package dev.xcrafttm.mcmanager.common;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

/**
 * Gson calls that work with every Gson the helpers meet: the plugin bundles a recent one, the
 * helper mods use the game's (2.8.0 in 1.17, without parseString or a public deepCopy).
 */
public final class Json {
    private Json() {
    }

    @SuppressWarnings("deprecation")
    public static JsonElement parse(String text) {
        return new JsonParser().parse(text);
    }

    public static JsonObject parseObject(String text) {
        return parse(text).getAsJsonObject();
    }

    @SuppressWarnings("unchecked")
    public static <T extends JsonElement> T copy(T element) {
        return (T) parse(element.toString());
    }
}
