import type { KeyboardEvent as ReactKeyboardEvent } from 'react';
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';

const REDUCED_MOTION = '(prefers-reduced-motion: reduce)';

function motionQuery() {
  return typeof window === 'undefined' || !window.matchMedia ? null : window.matchMedia(REDUCED_MOTION);
}

/** Whether the system asks for less motion right now (for code outside React). */
export const prefersReducedMotion = () => motionQuery()?.matches ?? false;

function subscribeMotion(onChange: () => void) {
  const q = motionQuery();
  q?.addEventListener('change', onChange);
  return () => q?.removeEventListener('change', onChange);
}

/** Follows the system's "reduce motion" setting: idle animations stop, glides become jumps. */
export function usePrefersReducedMotion() {
  return useSyncExternalStore(subscribeMotion, prefersReducedMotion, () => false);
}

function subscribeVisibility(onChange: () => void) {
  document.addEventListener('visibilitychange', onChange);
  return () => document.removeEventListener('visibilitychange', onChange);
}

/** Whether the page is visible (not a background tab or a minimised window). */
export function usePageVisible() {
  return useSyncExternalStore(
    subscribeVisibility,
    () => document.visibilityState !== 'hidden',
    () => true,
  );
}

/**
 * Enter that should submit, send or pick, and not the Enter that confirms a word typed with an input
 * method (Japanese, Chinese, Korean, …). Safari has already cleared `isComposing` on that keystroke,
 * but it reports key code 229 for it.
 */
export function isSubmitEnter(e: ReactKeyboardEvent) {
  return e.key === 'Enter' && !e.nativeEvent.isComposing && e.keyCode !== 229;
}

/**
 * Closes a tab from the keyboard and keeps the focus in its tab list: on the tab that is selected
 * afterwards, instead of losing it to the page when the focused tab disappears.
 */
export function closeTabWithFocus(tab: HTMLElement, close: () => void) {
  const list = tab.closest('[role="tablist"]');
  close();
  requestAnimationFrame(() => {
    const next =
      list?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]') ??
      list?.querySelector<HTMLElement>('[role="tab"]');
    next?.focus();
  });
}

/**
 * Renders a long list in steps: the first `step` entries, and the next ones whenever the element
 * holding `sentinel` (put after the last rendered entry) comes into view. Long lists (players, the
 * item picker) then cost what is on screen, not what exists. `atLeast` keeps an entry further down
 * (the selected one) rendered; `resetKey` starts over (a new search or filter).
 */
export function useIncremental(total: number, step: number, { atLeast = 0, resetKey }: { atLeast?: number; resetKey?: unknown } = {}) {
  const [limit, setLimit] = useState(step);
  const [node, setNode] = useState<HTMLElement | null>(null);
  const key = useRef(resetKey);
  if (key.current !== resetKey) {
    key.current = resetKey;
    if (limit !== step) setLimit(step);
  }
  const count = Math.min(total, Math.max(limit, atLeast));
  useEffect(() => {
    if (!node || count >= total || typeof IntersectionObserver === 'undefined') return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) setLimit((l) => Math.max(l, count) + step);
      },
      { rootMargin: '400px' },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [node, count, total, step]);
  return { count, sentinel: setNode, more: count < total };
}
