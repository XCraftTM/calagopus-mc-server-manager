package dev.xcrafttm.mcmanager.common;

/**
 * A refusal the panel can tell apart by its {@code code} (the text stays for people and for panels
 * that match on it):
 * <ul>
 * <li>{@code unsupported}: this helper or platform has no such request, action or feature</li>
 * <li>{@code not_run}: the server never started the work in time, and it will not run later</li>
 * <li>{@code still_running}: the work started and is still going; it will finish</li>
 * </ul>
 */
public final class BridgeError extends IllegalStateException {
    private static final long serialVersionUID = 1L;
    public static final String UNSUPPORTED = "unsupported";
    public static final String NOT_RUN = "not_run";
    public static final String STILL_RUNNING = "still_running";

    public final String code;

    public BridgeError(String code, String message) {
        super(message);
        this.code = code;
    }

    public static BridgeError unsupported(String message) {
        return new BridgeError(UNSUPPORTED, message);
    }

    public static BridgeError notRun() {
        return new BridgeError(NOT_RUN, "the server did not run the request in time (lagging?)");
    }

    public static BridgeError stillRunning() {
        return new BridgeError(STILL_RUNNING, "the server is still working on the request");
    }
}
