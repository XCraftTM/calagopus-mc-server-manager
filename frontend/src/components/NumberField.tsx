import type { NumberInputHandlers, NumberInputProps } from '@mantine/core';
import { forwardRef, useEffect, useImperativeHandle, useRef } from 'react';
import NumberInput from '@/elements/input/NumberInput.tsx';

/**
 * What a number input holds: a number, or the text being typed (`''`, `'-'`, `'1.'`). Forms keep this
 * as it is and read it with `toNumber`, so an emptied field never turns into 0 behind the user's back.
 */
export type NumberValue = number | string;

/** The number in a number input, or `null` while it is empty or not a number (yet). */
export function toNumber(v: NumberValue | null | undefined): number | null {
  if (typeof v === 'number') return Number.isFinite(v) ? v : null;
  if (typeof v !== 'string' || v.trim() === '') return null;
  const n = Number(v);
  return Number.isFinite(n) ? n : null;
}

/** Whether a number input holds a number inside `[min, max]`. */
export function numberInRange(v: NumberValue | null | undefined, min = -Infinity, max = Infinity) {
  const n = toNumber(v);
  return n !== null && n >= min && n <= max;
}

/**
 * The panel's number input, plus: while it has focus, the mouse wheel steps the value up and down
 * (with its step, min and max) instead of scrolling the page.
 */
const NumberField = forwardRef<HTMLInputElement, NumberInputProps>((props, ref) => {
  const handlers = useRef<NumberInputHandlers>(undefined);
  const input = useRef<HTMLInputElement>(null);
  useImperativeHandle(ref, () => input.current as HTMLInputElement);
  const { disabled, readOnly } = props;

  useEffect(() => {
    const el = input.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (document.activeElement !== el || disabled || readOnly || e.deltaY === 0) return;
      e.preventDefault();
      if (e.deltaY < 0) handlers.current?.increment();
      else handlers.current?.decrement();
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [disabled, readOnly]);

  return <NumberInput ref={input} handlersRef={handlers} {...props} />;
});

export default NumberField;
