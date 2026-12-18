package dev.xcrafttm.mcmanager.fabric.mixin;

import dev.xcrafttm.mcmanager.fabric.FabricEntry;
import dev.xcrafttm.mcmanager.mod.ModHandler;
import net.minecraft.commands.Commands;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
//#if MC >= 26.4
import com.mojang.brigadier.CommandDispatcher;
import net.minecraft.commands.CommandBuildContext;
import net.minecraft.commands.CommandSourceStack;
//#endif

/** /panelreply, registered whenever the server builds its commands (start and /reload). */
@Mixin(Commands.class)
public abstract class CommandsMixin {
    //#if MC >= 26.4
    // since 26.4 the commands are filled into a dispatcher the class no longer hands out
    @Inject(method = "registerVanillaCommands", at = @At("RETURN"))
    private static void calagopus$commands(
            CommandDispatcher<CommandSourceStack> dispatcher, Commands.CommandSelection selection, CommandBuildContext context, CallbackInfo ci) {
        ModHandler.registerCommands(dispatcher, () -> FabricEntry.handler);
    }
    //#else
    @Inject(method = "<init>", at = @At("RETURN"))
    private void calagopus$commands(CallbackInfo ci) {
        ModHandler.registerCommands(((Commands) (Object) this).getDispatcher(), () -> FabricEntry.handler);
    }
    //#endif
}
