import { Text } from '@mantine/core';
import { useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Select from '@/elements/input/Select.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api } from '../lib/api.ts';
import { useLangFns } from '../lib/gameData.ts';
import { useServerUuid } from '../lib/hooks.ts';
import type { Location } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import NumberInput, { type NumberValue, toNumber } from './NumberField.tsx';

/**
 * A teleport target as its fields hold it (a number, or the text being typed); an empty Y means
 * "on top of the highest block there". Read the coordinates with `toNumber`.
 */
export interface TeleportTarget {
  dimension: string;
  x: NumberValue;
  y: NumberValue;
  z: NumberValue;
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

  const x = toNumber(target.x);
  const z = toNumber(target.z);
  const typedY = toNumber(target.y);
  // an empty X or Z is not "0": nobody is sent to the world's origin by an emptied field
  const valid = x !== null && z !== null && (target.y === '' || typedY !== null);

  const submit = async () => {
    if (busy || x === null || z === null || !valid) return;
    setBusy(true);
    try {
      let y = typedY;
      if (y === null) {
        const found = await api.surface(server, target.dimension, Math.floor(x), Math.floor(z));
        if (found === null) {
          addToast(t('location.noSurface', {}), 'error');
          return;
        }
        y = found;
        setTarget({ ...target, y });
      }
      await onTeleport({ dimension: target.dimension, x, y, z });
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
          label={t('location.x', {})}
          value={target.x}
          decimalScale={2}
          error={x === null}
          onChange={(v) => setTarget({ ...target, x: v, y: '' })}
        />
        <NumberInput
          label={t('location.y', {})}
          placeholder={t('location.autoY', {})}
          value={target.y}
          decimalScale={2}
          error={target.y !== '' && typedY === null}
          onChange={(v) => setTarget({ ...target, y: v })}
        />
        <NumberInput
          label={t('location.z', {})}
          value={target.z}
          decimalScale={2}
          error={z === null}
          onChange={(v) => setTarget({ ...target, z: v, y: '' })}
        />
      </Group>
      <Text size='xs' c='dimmed'>
        {t('location.pickHelp', {})}
      </Text>
      <Button loading={busy} disabled={!valid} onClick={() => void submit()}>
        {t('location.teleport', {})}
      </Button>
    </Stack>
  );
}
