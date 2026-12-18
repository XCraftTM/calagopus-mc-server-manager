package dev.xcrafttm.mcmanager.forge;

import dev.xcrafttm.mcmanager.mod.ModHandler;
import net.minecraftforge.event.RegisterCommandsEvent;
import net.minecraftforge.event.ServerChatEvent;
import net.minecraftforge.fml.ModContainer;
import net.minecraftforge.fml.common.Mod;
//#if MC >= 1.18
import net.minecraftforge.event.server.ServerStartedEvent;
import net.minecraftforge.event.server.ServerStoppingEvent;
//#else
import net.minecraftforge.fml.event.server.FMLServerStartedEvent;
import net.minecraftforge.fml.event.server.FMLServerStoppingEvent;
//#endif
//#if MC >= 1.21.6
import net.minecraftforge.eventbus.api.listener.Priority;
import net.minecraftforge.fml.javafmlmod.FMLJavaModLoadingContext;
//#else
import net.minecraftforge.common.MinecraftForge;
import net.minecraftforge.eventbus.api.EventPriority;
import net.minecraftforge.fml.ModLoadingContext;
//#endif

import java.util.logging.Level;
import java.util.logging.Logger;

/** Forge entry: the bridge starts with the server and stops with it. */
@Mod("calagopus_mcmanager")
public final class ForgeEntry {
    private static final Logger LOGGER = Logger.getLogger("CalagopusMcManager");
    private final ModContainer container;
    private volatile ModHandler handler;

    //#if MC >= 1.21.6
    // EventBus 7: every event has its own bus
    public ForgeEntry(FMLJavaModLoadingContext context) {
        this.container = context.getContainer();
        ServerStartedEvent.BUS.addListener(this::started);
        ServerStoppingEvent.BUS.addListener(this::stopping);
        // after every other mod; a cancelled message doesn't get this far
        ServerChatEvent.BUS.addListener(Priority.LOWEST, this::chat);
        RegisterCommandsEvent.BUS.addListener(e -> ModHandler.registerCommands(e.getDispatcher(), () -> handler));
    }
    //#else
    public ForgeEntry() {
        this.container = ModLoadingContext.get().getActiveContainer();
        MinecraftForge.EVENT_BUS.addListener(this::started);
        MinecraftForge.EVENT_BUS.addListener(this::stopping);
        // after every other mod, and not at all when one of them cancelled the message
        MinecraftForge.EVENT_BUS.addListener(EventPriority.LOWEST, false, ServerChatEvent.class, this::chat);
        MinecraftForge.EVENT_BUS.addListener((RegisterCommandsEvent e) -> ModHandler.registerCommands(e.getDispatcher(), () -> handler));
    }
    //#endif

    //#if MC >= 1.18
    private void started(ServerStartedEvent event) {
    //#else
    private void started(FMLServerStartedEvent event) {
    //#endif
        // singleplayer worlds run a server too; the panel only manages dedicated ones
        if (!event.getServer().isDedicatedServer()) return;
        handler = new ModHandler(event.getServer(), "forge", LOGGER);
        try {
            //#if MC >= 1.17
            java.nio.file.Path file = container.getModInfo().getOwningFile().getFile().getFilePath();
            //#else
            java.nio.file.Path file = ((net.minecraftforge.fml.loading.moddiscovery.ModFileInfo) container.getModInfo().getOwningFile()).getFile().getFilePath();
            //#endif
            handler.start(file, container.getModInfo().getVersion().toString());
        } catch (Exception e) {
            LOGGER.log(Level.WARNING, "Could not start the panel bridge", e);
        }
    }

    //#if MC >= 1.18
    private void stopping(ServerStoppingEvent event) {
    //#else
    private void stopping(FMLServerStoppingEvent event) {
    //#endif
        if (handler != null) handler.stop();
        handler = null;
    }

    private void chat(ServerChatEvent event) {
        ModHandler h = handler;
        if (h == null) return;
        //#if MC < 1.21.6
        if (event.isCanceled()) return;
        //#endif
        //#if MC >= 1.19
        h.onChat(event.getPlayer(), event.getRawText());
        //#else
        h.onChat(event.getPlayer(), event.getMessage());
        //#endif
    }
}
