package dev.xcrafttm.mcmanager.fabric;

import org.objectweb.asm.tree.AbstractInsnNode;
import org.objectweb.asm.tree.ClassNode;
import org.objectweb.asm.tree.MethodInsnNode;
import org.objectweb.asm.tree.MethodNode;
import org.spongepowered.asm.mixin.extensibility.IMixinConfigPlugin;
import org.spongepowered.asm.mixin.extensibility.IMixinInfo;

import java.util.List;
import java.util.Set;
import java.util.logging.Logger;

/**
 * The helper's hooks into the server are optional (the mixin config requires none of them): a
 * hook that doesn't fit this server must not keep it from starting. Mixin skips such a hook
 * without a word, so this says which part of the helper is missing.
 */
public final class HookCheck implements IMixinConfigPlugin {
    private static final Logger LOGGER = Logger.getLogger("CalagopusMcManager");

    @Override
    public void onLoad(String mixinPackage) {
    }

    @Override
    public String getRefMapperConfig() {
        return null;
    }

    @Override
    public boolean shouldApplyMixin(String targetClassName, String mixinClassName) {
        return true;
    }

    @Override
    public void acceptTargets(Set<String> myTargets, Set<String> otherTargets) {
    }

    @Override
    public List<String> getMixins() {
        return null;
    }

    @Override
    public void preApply(String targetClassName, ClassNode targetClass, String mixinClassName, IMixinInfo mixinInfo) {
    }

    @Override
    public void postApply(String targetClassName, ClassNode targetClass, String mixinClassName, IMixinInfo mixinInfo) {
        try {
            String missing = consequence(mixinClassName);
            if (missing == null || callsHook(targetClass)) return;
            LOGGER.warning("[CalagopusMcManager] A hook into " + targetClassName + " does not fit this server: " + missing
                    + " The server runs without it; please report this with the server's exact version.");
        } catch (Throwable ignored) {
            // only a check
        }
    }

    /** The handlers are named calagopus$...; an applied hook is a call to one of them from the server's own code. */
    private static boolean callsHook(ClassNode target) {
        for (MethodNode method : target.methods) {
            if (method.name.contains("calagopus$")) continue;
            for (AbstractInsnNode insn = method.instructions.getFirst(); insn != null; insn = insn.getNext()) {
                if (insn instanceof MethodInsnNode && ((MethodInsnNode) insn).name.contains("calagopus$")) return true;
            }
        }
        return false;
    }

    private static String consequence(String mixinClassName) {
        if (mixinClassName.endsWith(".PlayerListMixin")) return "the panel's chat view will not show what players say.";
        if (mixinClassName.endsWith(".CommandsMixin")) return "players have no /panelreply to answer private messages from the panel.";
        if (mixinClassName.endsWith(".DedicatedServerMixin")) return "the panel bridge will not start, the panel works without the helper.";
        if (mixinClassName.endsWith(".MinecraftServerMixin")) return "the panel bridge is not closed when the server stops.";
        return null;
    }
}
