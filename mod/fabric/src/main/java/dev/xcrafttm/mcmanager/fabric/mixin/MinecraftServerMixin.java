package dev.xcrafttm.mcmanager.fabric.mixin;

import dev.xcrafttm.mcmanager.fabric.FabricEntry;
import net.minecraft.server.MinecraftServer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(MinecraftServer.class)
public abstract class MinecraftServerMixin {
    @Inject(method = "stopServer", at = @At("HEAD"))
    private void calagopus$stopping(CallbackInfo ci) {
        FabricEntry.serverStopping();
    }
}
