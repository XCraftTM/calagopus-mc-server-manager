package dev.xcrafttm.mcmanager.fabric;

import dev.xcrafttm.mcmanager.mod.ModHandler;
import net.fabricmc.api.DedicatedServerModInitializer;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.server.MinecraftServer;

import java.nio.file.Path;
import java.util.logging.Level;
import java.util.logging.Logger;

/** Fabric (and Quilt) entry: the bridge starts with the server and stops with it (see the mixins). */
public final class FabricEntry implements DedicatedServerModInitializer {
    public static final Logger LOGGER = Logger.getLogger("CalagopusMcManager");
    public static volatile ModHandler handler;

    @Override
    public void onInitializeServer() {
    }

    public static void serverStarted(MinecraftServer server) {
        // Quilt runs Fabric mods too; tell the panel which loader it is
        String platform = FabricLoader.getInstance().isModLoaded("quilt_loader") ? "quilt" : "fabric";
        handler = new ModHandler(server, platform, LOGGER);
        try {
            net.fabricmc.loader.api.ModContainer mod = FabricLoader.getInstance().getModContainer("calagopus_mcmanager").orElseThrow(IllegalStateException::new);
            Path jar = mod.getOrigin().getPaths().get(0);
            handler.start(jar, mod.getMetadata().getVersion().getFriendlyString());
        } catch (Exception e) {
            LOGGER.log(Level.WARNING, "Could not start the panel bridge", e);
        }
    }

    public static void serverStopping() {
        if (handler != null) handler.stop();
        handler = null;
    }
}
