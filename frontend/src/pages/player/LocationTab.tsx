import { faBed, faLocationDot, faSkull } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useEffect, useMemo, useState } from 'react';
import Button from '@/elements/buttons/Button.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Select from '@/elements/input/Select.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { PlayerHead } from '../../components/Skin.tsx';
import TeleportForm, { type TeleportTarget } from '../../components/TeleportForm.tsx';
import WorldMap, { type MapMarker } from '../../components/WorldMap.tsx';
import { api, qk } from '../../lib/api.ts';
import { useLangFns } from '../../lib/gameData.ts';
import { useCan, useOverview, usePlayerMutations, useServerUuid } from '../../lib/hooks.ts';
import { useLivePositions } from '../../lib/stream.ts';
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
  const [target, setTarget] = useState<TeleportTarget>({
    dimension: view.dimension,
    x: view.pos[0],
    y: view.pos[1],
    z: view.pos[2],
  });
  // the fast positions (4 a second, while this tab is open) win over the player data's
  const live = useLivePositions(server)?.players.find((p) => p.uuid === view.uuid);
  const here = {
    pos: live?.pos ?? view.pos,
    yaw: live?.yaw ?? view.rotation[0],
    dimension: live?.dimension ?? view.dimension,
  };
  useEffect(() => setShown(here.dimension), [here.dimension]);

  const dims = overview?.info.layout?.dimensions.map((d) => d.id) ?? [view.dimension];
  const dim = index?.dimensions.find((d) => d.id === shown);

  const markers: MapMarker[] = useMemo(() => {
    const list: MapMarker[] = [];
    if (here.dimension === shown) {
      list.push({
        id: 'player',
        x: here.pos[0],
        z: here.pos[2],
        yaw: here.yaw,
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
  }, [view, shown, detail.summary, t, here.pos[0], here.pos[2], here.yaw, here.dimension]);

  const teleport = (loc: Location) => m.update({ location: loc }).catch(() => undefined);

  const place = (label: string, loc: Location | null, icon: typeof faBed) =>
    loc && (
      <Group justify='space-between' wrap='nowrap' gap='xs'>
        <Group gap='xs' wrap='nowrap' className='min-w-0'>
          <FontAwesomeIcon icon={icon} className='shrink-0' />
          <div className='min-w-0'>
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
            className='shrink-0'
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
            center={here.dimension === shown ? [here.pos[0], here.pos[2]] : undefined}
            initialZoom={2}
            // as tall as the cards beside it on wide screens, without pushing them off a short one
            height='clamp(420px, calc(100vh - 400px), 760px)'
            onPick={editable ? (x, z) => setTarget({ dimension: shown, x, y: '', z }) : undefined}
            pickLabel={t('location.pick', {})}
          />
        ) : (
          <Alert color='gray'>{t('location.noMap', {})}</Alert>
        )}
      </Stack>
      <Stack>
        <TitleCard title={t('location.current', {})} icon={<FontAwesomeIcon icon={faLocationDot} />}>
          <Stack gap={6}>
            <Text size='sm'>{names.dimension(here.dimension)}</Text>
            <Text size='xl' fw={700} ff='monospace'>
              {here.pos.map((v) => v.toFixed(1)).join(' / ')}
            </Text>
            <Text size='xs' c='dimmed'>
              {t('location.facing', {
                direction: t(`location.directions.${facing(here.yaw ?? 0)}`, {}),
                yaw: Number(here.yaw ?? 0).toFixed(0),
                pitch: Number(view.rotation?.[1] ?? 0).toFixed(0),
              })}
            </Text>
            <Text
              size='xs'
              c='dimmed'
            >{`${t('location.chunk', {})}: ${Math.floor(here.pos[0] / 16)}, ${Math.floor(here.pos[2] / 16)} · ${t('location.region', {})}: r.${Math.floor(here.pos[0] / 512)}.${Math.floor(here.pos[2] / 512)}.mca`}</Text>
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
            <TeleportForm target={target} setTarget={setTarget} dimensions={dims} onTeleport={teleport} />
          </TitleCard>
        )}
      </Stack>
    </div>
  );
}
