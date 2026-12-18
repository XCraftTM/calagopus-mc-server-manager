package dev.xcrafttm.mcmanager.neoforge;

import dev.xcrafttm.mcmanager.mod.ModHandler;
import net.neoforged.bus.api.EventPriority;
import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.ModContainer;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.common.NeoForge;
import net.neoforged.neoforge.event.RegisterCommandsEvent;
import net.neoforged.neoforge.event.ServerChatEvent;
import net.neoforged.neoforge.event.server.ServerStartedEvent;
import net.neoforged.neoforge.event.server.ServerStoppingEvent;
//#if MC >= 1.20.5
import net.neoforged.api.distmarker.Dist;
//#else
import net.neoforged.fml.ModList;
//#endif

import java.util.logging.Level;
import java.util.logging.Logger;

/** NeoForge entry: the bridge starts with the server and stops with it. */
//#if MC >= 1.20.5
@Mod(value = "calagopus_mcmanager", dist = Dist.DEDICATED_SERVER)
//#else
@Mod("calagopus_mcmanager")
//#endif
public final class NeoForgeEntry {
    private static final Logger LOGGER = Logger.getLogger("CalagopusMcManager");
    private final ModContainer container;
    private volatile ModHandler handler;

    //#if MC >= 1.20.5
    public NeoForgeEntry(IEventBus modBus, ModContainer container) {
        this.container = container;
    //#else
    public NeoForgeEntry(IEventBus modBus) {
        this.container = ModList.get().getModContainerById("calagopus_mcmanager").orElseThrow(IllegalStateException::new);
    //#endif
        NeoForge.EVENT_BUS.addListener(this::started);
        NeoForge.EVENT_BUS.addListener(this::stopping);
        // after every other mod, and not at all when one of them cancelled the message
        NeoForge.EVENT_BUS.addListener(EventPriority.LOWEST, false, ServerChatEvent.class, this::chat);
        NeoForge.EVENT_BUS.addListener((RegisterCommandsEvent e) -> ModHandler.registerCommands(e.getDispatcher(), () -> handler));
    }

    private void started(ServerStartedEvent event) {
        // singleplayer worlds run a server too; the panel only manages dedicated ones
        if (!event.getServer().isDedicatedServer()) return;
        handler = new ModHandler(event.getServer(), "neoforge", LOGGER);
        try {
            java.nio.file.Path file = container.getModInfo().getOwningFile().getFile().getFilePath();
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
        ModHandler h = handler;
        if (h != null && !event.isCanceled()) h.onChat(event.getPlayer(), event.getRawText());
    }
}
