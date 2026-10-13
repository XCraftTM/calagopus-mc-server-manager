package dev.xcrafttm.mcmanager.neoforge;

import dev.xcrafttm.mcmanager.mod.ModHandler;
import net.neoforged.neoforge.event.RegisterCommandsEvent;
import net.neoforged.api.distmarker.Dist;
import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.ModContainer;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.common.NeoForge;
import net.neoforged.neoforge.event.ServerChatEvent;
import net.neoforged.neoforge.event.server.ServerStartedEvent;
import net.neoforged.neoforge.event.server.ServerStoppingEvent;

import java.util.logging.Level;
import java.util.logging.Logger;

/** NeoForge entry: the bridge starts with the server and stops with it. */
@Mod(value = "calagopus_mcmanager", dist = Dist.DEDICATED_SERVER)
public final class NeoForgeEntry {
    private static final Logger LOGGER = Logger.getLogger("CalagopusMcManager");
    private final ModContainer container;
    private volatile ModHandler handler;

    public NeoForgeEntry(IEventBus modBus, ModContainer container) {
        this.container = container;
        NeoForge.EVENT_BUS.addListener(this::started);
        NeoForge.EVENT_BUS.addListener(this::stopping);
        NeoForge.EVENT_BUS.addListener(this::chat);
        NeoForge.EVENT_BUS.addListener((RegisterCommandsEvent e) -> ModHandler.registerCommands(e.getDispatcher(), () -> handler));
    }

    private void started(ServerStartedEvent event) {
        handler = new ModHandler(event.getServer(), "neoforge", LOGGER);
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
        if (h != null && !event.isCanceled()) h.onChat(event.getPlayer(), event.getRawText());
    }
}
