import type { NumberInputHandlers, NumberInputProps } from '@mantine/core';
import { forwardRef, useEffect, useImperativeHandle, useRef } from 'react';
import NumberInput from '@/elements/input/NumberInput.tsx';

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
