package dev.xcrafttm.mcmanager.fabric.mixin;

import dev.xcrafttm.mcmanager.fabric.FabricEntry;
import net.minecraft.server.players.PlayerList;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
//#if MC >= 1.19.1
import net.minecraft.network.chat.ChatType;
import net.minecraft.network.chat.PlayerChatMessage;
import net.minecraft.server.level.ServerPlayer;
//#else
import net.minecraft.network.chat.ChatType;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.TranslatableComponent;
import net.minecraft.server.level.ServerPlayer;
import java.util.UUID;
//#endif

/** Player chat as it is broadcast (after other mods could cancel or change it). */
@Mixin(PlayerList.class)
public abstract class PlayerListMixin {
    //#if MC >= 1.19.1
    @Inject(method = "broadcastChatMessage(Lnet/minecraft/network/chat/PlayerChatMessage;Lnet/minecraft/server/level/ServerPlayer;Lnet/minecraft/network/chat/ChatType$Bound;)V", at = @At("HEAD"))
    private void calagopus$chat(PlayerChatMessage message, ServerPlayer sender, ChatType.Bound type, CallbackInfo ci) {
        dev.xcrafttm.mcmanager.mod.ModHandler h = FabricEntry.handler;
        //#if MC >= 1.19.3
        if (h != null) h.onChat(sender, message.decoratedContent().getString());
        //#else
        if (h != null) h.onChat(sender, message.serverContent().getString());
        //#endif
    }
    //#else
    // before 1.19: chat is a broadcast message "chat.type.text" with the name and the text
    @Inject(method = "broadcastMessage(Lnet/minecraft/network/chat/Component;Lnet/minecraft/network/chat/ChatType;Ljava/util/UUID;)V", at = @At("HEAD"))
    private void calagopus$chat(Component message, ChatType type, UUID sender, CallbackInfo ci) {
        dev.xcrafttm.mcmanager.mod.ModHandler h = FabricEntry.handler;
        if (h == null || type != ChatType.CHAT || !(message instanceof TranslatableComponent)) return;
        Object[] args = ((TranslatableComponent) message).getArgs();
        ServerPlayer player = ((PlayerList) (Object) this).getPlayer(sender);
        if (player == null || args.length < 2) return;
        h.onChat(player, args[1] instanceof Component ? ((Component) args[1]).getString() : String.valueOf(args[1]));
    }
    //#endif
}
