package dev.xcrafttm.mcmanager.forge;

import dev.xcrafttm.mcmanager.mod.ModHandler;
import net.minecraftforge.event.RegisterCommandsEvent;
import net.minecraftforge.event.ServerChatEvent;
import net.minecraftforge.event.server.ServerStartedEvent;
import net.minecraftforge.event.server.ServerStoppingEvent;
import net.minecraftforge.fml.ModContainer;
import net.minecraftforge.fml.common.Mod;
import net.minecraftforge.fml.javafmlmod.FMLJavaModLoadingContext;

import java.util.logging.Level;
import java.util.logging.Logger;

/** Forge entry: the bridge starts with the server and stops with it. */
@Mod("calagopus_mcmanager")
public final class ForgeEntry {
    private static final Logger LOGGER = Logger.getLogger("CalagopusMcManager");
    private final ModContainer container;
    private volatile ModHandler handler;

    public ForgeEntry(FMLJavaModLoadingContext context) {
        this.container = context.getContainer();
        ServerStartedEvent.BUS.addListener(this::started);
        ServerStoppingEvent.BUS.addListener(this::stopping);
        ServerChatEvent.BUS.addListener(this::chat);
        RegisterCommandsEvent.BUS.addListener(e -> ModHandler.registerCommands(e.getDispatcher(), () -> handler));
    }

    private void started(ServerStartedEvent event) {
        // singleplayer worlds run a server too; the panel only manages dedicated ones
        if (!event.getServer().isDedicatedServer()) return;
        handler = new ModHandler(event.getServer(), "forge", LOGGER);
        try {
            var file = container.getModInfo().getOwningFile().getFile().getFilePath();
            handler.start(file, container.getModInfo().getVersion().toString());
        } catch (Exception e) {
            LOGGER.log(Level.WARNING, "Could not start the panel bridge", e);
        }
    }

    private void stopping(ServerStoppingEvent event) {
        if (handler != null) handler.stop();
        handler = null;
    }

    private void chat(ServerChatEvent event) {
        var h = handler;
        if (h != null) h.onChat(event.getPlayer(), event.getRawText());
    }
}
