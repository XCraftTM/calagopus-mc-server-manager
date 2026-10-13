package dev.xcrafttm.mcmanager.fabric.mixin;

import dev.xcrafttm.mcmanager.fabric.FabricEntry;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.dedicated.DedicatedServer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(DedicatedServer.class)
public abstract class DedicatedServerMixin {
    @Inject(method = "initServer", at = @At("RETURN"))
    private void calagopus$started(CallbackInfoReturnable<Boolean> cir) {
        if (cir.getReturnValueZ()) FabricEntry.serverStarted((MinecraftServer) (Object) this);
    }
}
