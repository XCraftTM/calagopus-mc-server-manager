package dev.xcrafttm.mcmanager.bukkit;

import org.bukkit.Bukkit;

/** The server's Minecraft version (from "1.8.8-R0.1-SNAPSHOT", "1.21.11-R0.1-SNAPSHOT", "26.1.2-R0.1-SNAPSHOT"). */
final class Version {
    private static final int[] CURRENT = parse(Bukkit.getBukkitVersion());

    private Version() {
    }

    static int[] parse(String version) {
        String[] parts = version.split("-")[0].split("\\.");
        int[] v = new int[3];
        for (int i = 0; i < 3 && i < parts.length; i++) {
            try {
                v[i] = Integer.parseInt(parts[i].replaceAll("[^0-9].*", ""));
            } catch (NumberFormatException ignored) {
            }
        }
        return v;
    }

    /** True on {@code major.minor.patch} or newer (26.x counts as newer than every 1.x). */
    static boolean atLeast(int major, int minor, int patch) {
        int[] want = {major, minor, patch};
        for (int i = 0; i < 3; i++) {
            if (CURRENT[i] != want[i]) return CURRENT[i] > want[i];
        }
        return true;
    }

    static boolean atLeast(int major, int minor) {
        return atLeast(major, minor, 0);
    }

    static String string() {
        return CURRENT[0] + "." + CURRENT[1] + (CURRENT[2] > 0 ? "." + CURRENT[2] : "");
    }
}
