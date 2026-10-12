import type { ReactNode } from 'react';
import Group from '@/elements/layout/Group.tsx';

/** Form and dialog buttons, on the left where they are easy to find and hit. */
export default function FormFooter({ children }: { children: ReactNode }) {
  return (
    <Group mt='md' justify='flex-start' gap='xs'>
      {children}
    </Group>
  );
}
