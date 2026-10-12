import { Text } from '@mantine/core';
import { useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import NumberInput from '@/elements/input/NumberInput.tsx';
import Select from '@/elements/input/Select.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api } from '../lib/api.ts';
import { useLangFns } from '../lib/gameData.ts';
import { useServerUuid } from '../lib/hooks.ts';
import type { Location } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

/** A teleport target; an empty Y means "on top of the highest block there". */
export interface TeleportTarget {
  dimension: string;
  x: number;
  y: number | '';
  z: number;
}

export default function TeleportForm({
  target,
  setTarget,
  dimensions,
  onTeleport,
}: {
  target: TeleportTarget;
  setTarget: (t: TeleportTarget) => void;
  dimensions: string[];
  onTeleport: (loc: Location) => Promise<unknown>;
}) {
  const { t } = useExtTranslations();
  const names = useLangFns();
  const server = useServerUuid();
  const { addToast } = useToast();
  const [busy, setBusy] = useState(false);

  const submit = async () => {
    setBusy(true);
    try {
      let y = target.y;
      if (y === '') {
        const found = await api.surface(server, target.dimension, Math.floor(target.x), Math.floor(target.z));
        if (found === null) {
          addToast(t('location.noSurface', {}), 'error');
          return;
        }
        y = found;
        setTarget({ ...target, y });
      }
      await onTeleport({ dimension: target.dimension, x: target.x, y, z: target.z });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(false);
    }
  };

  return (
    <Stack gap='xs'>
      <Select
        label={t('overview.dimension', {})}
        value={target.dimension}
        onChange={(v) => v && setTarget({ ...target, dimension: v, y: '' })}
        data={dimensions.map((d) => ({ value: d, label: names.dimension(d) }))}
      />
      <Group grow gap='xs'>
        <NumberInput
          label='X'
          value={target.x}
          decimalScale={2}
          onChange={(v) => setTarget({ ...target, x: Number(v), y: '' })}
        />
        <NumberInput
          label='Y'
          placeholder={t('location.autoY', {})}
          value={target.y}
          decimalScale={2}
          onChange={(v) => setTarget({ ...target, y: v === '' ? '' : Number(v) })}
        />
        <NumberInput
          label='Z'
          value={target.z}
          decimalScale={2}
          onChange={(v) => setTarget({ ...target, z: Number(v), y: '' })}
        />
      </Group>
      <Text size='xs' c='dimmed'>
        {t('location.pickHelp', {})}
      </Text>
      <Button loading={busy} onClick={() => void submit()}>
        {t('location.teleport', {})}
      </Button>
    </Stack>
  );
}
