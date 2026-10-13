package dev.xcrafttm.mcmanager.fabric.mixin;

import dev.xcrafttm.mcmanager.fabric.FabricEntry;
import dev.xcrafttm.mcmanager.mod.ModHandler;
import net.minecraft.commands.Commands;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** /panelreply, registered whenever the server builds its commands (start and /reload). */
@Mixin(Commands.class)
public abstract class CommandsMixin {
    @Inject(method = "<init>", at = @At("RETURN"))
    private void calagopus$commands(CallbackInfo ci) {
        ModHandler.registerCommands(((Commands) (Object) this).getDispatcher(), () -> FabricEntry.handler);
    }
}
