import { faBed, faLocationDot, faSkull } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useEffect, useMemo, useState } from 'react';
import Button from '@/elements/buttons/Button.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import NumberInput from '@/elements/input/NumberInput.tsx';
import Select from '@/elements/input/Select.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { PlayerHead } from '../../components/Skin.tsx';
import WorldMap, { type MapMarker } from '../../components/WorldMap.tsx';
import { api, qk } from '../../lib/api.ts';
import { useLangFns } from '../../lib/gameData.ts';
import { useCan, useOverview, usePlayerMutations, useServerUuid } from '../../lib/hooks.ts';
import type { Location, PlayerDetail } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

const FACING = ['south', 'southwest', 'west', 'northwest', 'north', 'northeast', 'east', 'southeast'] as const;
const facing = (yaw: number) => FACING[Math.round((((yaw % 360) + 360) % 360) / 45) % 8];

export default function LocationTab({ detail }: { detail: PlayerDetail }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const names = useLangFns();
  const can = useCan();
  const view = detail.data!;
  const m = usePlayerMutations(view.uuid, detail.summary.name);
  const editable = can.edit && detail.editable;
  const { data: overview } = useOverview();
  const { data: index } = useQuery({ queryKey: qk(server, 'map'), queryFn: () => api.map(server), enabled: can.map });
  const [shown, setShown] = useState(view.dimension);
  const [target, setTarget] = useState<Location>({
    dimension: view.dimension,
    x: view.pos[0],
    y: view.pos[1],
    z: view.pos[2],
    yaw: view.rotation[0],
  });
  useEffect(() => setShown(view.dimension), [view.dimension]);

  const dims = overview?.info.layout?.dimensions.map((d) => d.id) ?? [view.dimension];
  const dim = index?.dimensions.find((d) => d.id === shown);

  const markers: MapMarker[] = useMemo(() => {
    const list: MapMarker[] = [];
    if (view.dimension === shown) {
      list.push({
        id: 'player',
        x: view.pos[0],
        z: view.pos[2],
        yaw: view.rotation[0],
        label: detail.summary.name ?? view.uuid,
        highlight: true,
        icon: <PlayerHead uuid={view.uuid} name={detail.summary.name} texture={detail.summary.skin} size={26} />,
      });
    }
    if (view.respawn && view.respawn.dimension === shown) {
      list.push({
        id: 'respawn',
        x: view.respawn.x + 0.5,
        z: view.respawn.z + 0.5,
        label: t('location.respawn', {}),
        icon: <FontAwesomeIcon icon={faBed} className='mcm-marker-icon text-red-400' />,
      });
    }
    if (view.last_death && view.last_death.dimension === shown) {
      list.push({
        id: 'death',
        x: view.last_death.x + 0.5,
        z: view.last_death.z + 0.5,
        label: t('location.lastDeath', {}),
        icon: <FontAwesomeIcon icon={faSkull} className='mcm-marker-icon text-gray-200' />,
      });
    }
    return list;
  }, [view, shown, detail.summary, t]);

  const teleport = (loc: Location) => m.update({ location: loc }).catch(() => undefined);

  const place = (label: string, loc: Location | null, icon: typeof faBed) =>
    loc && (
      <Group justify='space-between' wrap='nowrap'>
        <Group gap='xs' wrap='nowrap'>
          <FontAwesomeIcon icon={icon} />
          <div>
            <Text size='sm'>{label}</Text>
            <Text
              size='xs'
              c='dimmed'
            >{`${names.dimension(loc.dimension)} · ${Math.floor(loc.x)}, ${Math.floor(loc.y)}, ${Math.floor(loc.z)}`}</Text>
          </div>
        </Group>
        {editable && (
          <Button
            size='xs'
            variant='light'
            onClick={() => teleport({ ...loc, x: loc.x + 0.5, z: loc.z + 0.5, y: loc.y + 1 })}
          >
            {t('location.teleportHere', {})}
          </Button>
        )}
      </Group>
    );

  return (
    <div className='grid grid-cols-1 xl:grid-cols-[1fr_340px] gap-4'>
      <Stack>
        {can.map && index && dims.length > 1 && (
          <Select
            className='w-64'
            value={shown}
            onChange={(v) => v && setShown(v)}
            data={dims.map((d) => ({ value: d, label: names.dimension(d) }))}
          />
        )}
        {can.map && dim ? (
          <WorldMap
            dimension={shown}
            regions={dim.regions}
            markers={markers}
            center={view.dimension === shown ? [view.pos[0], view.pos[2]] : undefined}
            initialZoom={2}
            height={520}
            onPick={editable ? (x, z) => setTarget({ ...target, dimension: shown, x, z }) : undefined}
            pickLabel={t('location.pick', {})}
          />
        ) : (
          <Alert color='gray'>{t('location.noMap', {})}</Alert>
        )}
      </Stack>
      <Stack>
        <TitleCard title={t('location.current', {})} icon={<FontAwesomeIcon icon={faLocationDot} />}>
          <Stack gap={6}>
            <Text size='sm'>{names.dimension(view.dimension)}</Text>
            <Text size='xl' fw={700} ff='monospace'>
              {view.pos.map((v) => v.toFixed(1)).join(' / ')}
            </Text>
            <Text size='xs' c='dimmed'>
              {t('location.facing', {
                direction: t(`location.directions.${facing(view.rotation[0])}`, {}),
                yaw: view.rotation[0].toFixed(0),
                pitch: view.rotation[1].toFixed(0),
              })}
            </Text>
            <Text
              size='xs'
              c='dimmed'
            >{`${t('location.chunk', {})}: ${Math.floor(view.pos[0] / 16)}, ${Math.floor(view.pos[2] / 16)} · ${t('location.region', {})}: r.${Math.floor(view.pos[0] / 512)}.${Math.floor(view.pos[2] / 512)}.mca`}</Text>
          </Stack>
        </TitleCard>
        <TitleCard title={t('location.places', {})} icon={<FontAwesomeIcon icon={faBed} />}>
          <Stack gap='sm'>
            {place(t('location.respawn', {}), view.respawn, faBed)}
            {place(t('location.lastDeath', {}), view.last_death, faSkull)}
            {!view.respawn && !view.last_death && (
              <Text size='sm' c='dimmed'>
                {t('location.noPlaces', {})}
              </Text>
            )}
          </Stack>
        </TitleCard>
        {editable && (
          <TitleCard title={t('location.teleport', {})} icon={<FontAwesomeIcon icon={faLocationDot} />}>
            <Stack gap='xs'>
              <Select
                label={t('overview.dimension', {})}
                value={target.dimension}
                onChange={(v) => v && setTarget({ ...target, dimension: v })}
                data={dims.map((d) => ({ value: d, label: names.dimension(d) }))}
              />
              <Group grow gap='xs'>
                <NumberInput
                  label='X'
                  value={target.x}
                  decimalScale={2}
                  onChange={(v) => setTarget({ ...target, x: Number(v) })}
                />
                <NumberInput
                  label='Y'
                  value={target.y}
                  decimalScale={2}
                  onChange={(v) => setTarget({ ...target, y: Number(v) })}
                />
                <NumberInput
                  label='Z'
                  value={target.z}
                  decimalScale={2}
                  onChange={(v) => setTarget({ ...target, z: Number(v) })}
                />
              </Group>
              <Text size='xs' c='dimmed'>
                {t('location.pickHelp', {})}
              </Text>
              <Button onClick={() => teleport(target)}>{t('location.teleport', {})}</Button>
            </Stack>
          </TitleCard>
        )}
      </Stack>
    </div>
  );
}
