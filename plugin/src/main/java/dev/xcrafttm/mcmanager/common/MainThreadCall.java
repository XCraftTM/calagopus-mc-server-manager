package dev.xcrafttm.mcmanager.common;

import java.util.concurrent.Callable;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Work handed to the server's main thread (or a Folia region) by a bridge thread that waits for
 * it. When the wait runs out before the work has started, the work is abandoned and never runs:
 * the panel has reported a failure by then and may have done the same thing another way, so
 * running it later would do it twice.
 */
public final class MainThreadCall<T> implements Runnable {
    private static final int PENDING = 0, STARTED = 1, ABANDONED = 2;

    private final Callable<T> task;
    private final AtomicInteger state = new AtomicInteger(PENDING);
    private final CompletableFuture<T> result = new CompletableFuture<>();

    public MainThreadCall(Callable<T> task) {
        this.task = task;
    }

    /** Runs the work, unless it was abandoned. This is what goes to the scheduler. */
    @Override
    public void run() {
        if (!state.compareAndSet(PENDING, STARTED)) return;
        try {
            result.complete(task.call());
        } catch (Throwable e) {
            result.completeExceptionally(e);
        }
    }

    /** The scheduler will never run it (Folia: the entity is gone). */
    public void fail(Throwable reason) {
        if (state.compareAndSet(PENDING, ABANDONED)) result.completeExceptionally(reason);
    }

    /** Waits as long as the request's {@link Budget} allows. */
    public T await() throws Exception {
        return await(Budget.remainingMs());
    }

    public T await(long timeoutMs) throws Exception {
        try {
            return result.get(timeoutMs, TimeUnit.MILLISECONDS);
        } catch (TimeoutException e) {
            if (state.compareAndSet(PENDING, ABANDONED)) throw BridgeError.notRun();
            // it has started: let it finish (it may have, just now)
            if (result.isDone()) return finished();
            throw BridgeError.stillRunning();
        } catch (InterruptedException e) {
            // the bridge is stopping
            state.compareAndSet(PENDING, ABANDONED);
            throw e;
        } catch (ExecutionException e) {
            throw unwrap(e);
        }
    }

    private T finished() throws Exception {
        try {
            return result.get();
        } catch (ExecutionException e) {
            throw unwrap(e);
        }
    }

    private static Exception unwrap(ExecutionException e) {
        return e.getCause() instanceof Exception ? (Exception) e.getCause() : e;
    }
}
