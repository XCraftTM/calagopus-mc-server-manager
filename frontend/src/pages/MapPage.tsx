import { Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useEffect, useMemo, useState } from 'react';
import { useNavigate } from 'react-router';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Switch from '@/elements/input/Switch.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { PlayerHead } from '../components/Skin.tsx';
import WorldMap, { type MapMarker } from '../components/WorldMap.tsx';
import { api, qk } from '../lib/api.ts';
import { useLangFns } from '../lib/gameData.ts';
import { usePlayers, useServerUuid } from '../lib/hooks.ts';
import { useExtTranslations } from '../translations.ts';

export default function MapPage() {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const navigate = useNavigate();
  const names = useLangFns();
  const {
    data: index,
    isLoading,
    error,
  } = useQuery({ queryKey: qk(server, 'map'), queryFn: () => api.map(server), refetchInterval: 60_000 });
  const { data: players } = usePlayers();
  const [dimension, setDimension] = useState<string | null>(null);
  const [showOffline, setShowOffline] = useState(false);
  const [focus, setFocus] = useState<[number, number] | undefined>(undefined);

  useEffect(() => {
    if (!dimension && index?.dimensions.length) setDimension(index.dimensions[0].id);
  }, [index, dimension]);

  const dim = index?.dimensions.find((d) => d.id === dimension) ?? null;
  const spawn = index?.worlds?.find((w) => w.dimension === dimension)?.spawn;

  const markers: MapMarker[] = useMemo(() => {
    const online = (players?.players ?? []).filter((p) => p.online && p.pos);
    const onlineIds = new Set(online.map((p) => p.uuid));
    const offline = showOffline
      ? (index?.saved_positions ?? [])
          .filter((s) => !onlineIds.has(s.uuid))
          .map((s) => ({
            ...(players?.players.find((p) => p.uuid === s.uuid) ?? { skin: null, name: s.name }),
            uuid: s.uuid,
            name: players?.players.find((p) => p.uuid === s.uuid)?.name ?? s.name,
            pos: s.pos,
            dimension: s.dimension,
            online: false,
            yaw: null,
          }))
      : [];
    return [...offline, ...online]
      .filter((p) => p.pos && p.dimension === dimension)
      .map((p) => ({
        id: p.uuid,
        x: p.pos![0],
        z: p.pos![2],
        yaw: p.online ? p.yaw : null,
        label: p.name ?? p.uuid,
        highlight: p.online,
        icon: (
          <PlayerHead
            uuid={p.uuid}
            name={p.name}
            texture={p.skin}
            size={24}
            className={p.online ? '' : 'mcm-offline-head'}
          />
        ),
        onClick: () => navigate(`/server/${server}/minecraft/players/${p.uuid}?tab=location`),
      }));
  }, [players, index, dimension, showOffline, server, navigate]);

  // pick a starting point once per dimension (live positions must not drag the view around)
  const [initial, setInitial] = useState<{ dimension: string; at: [number, number] } | null>(null);
  useEffect(() => {
    if (!dimension || initial?.dimension === dimension || (!markers.length && !spawn && !players)) return;
    const at: [number, number] = markers[0] ? [markers[0].x, markers[0].z] : spawn ? [spawn[0], spawn[2]] : [0, 0];
    setInitial({ dimension, at });
    setFocus(undefined);
  }, [dimension, markers, spawn, players, initial]);
  const center: [number, number] | undefined = focus ?? (initial?.dimension === dimension ? initial.at : undefined);

  return (
    <ServerContentContainer title={t('map.title', {})}>
      {isLoading ? (
        <Spinner.Centered />
      ) : error || !index ? (
        <Alert color='red'>{t('map.unavailable', {})}</Alert>
      ) : !index.enabled ? (
        <Alert color='gray'>{t('map.disabled', {})}</Alert>
      ) : (
        <Stack>
          <Group justify='space-between'>
            <SegmentedControl
              value={dimension ?? ''}
              onChange={setDimension}
              data={index.dimensions.map((d) => ({ value: d.id, label: names.dimension(d.id) }))}
            />
            <Switch
              label={t('map.showOffline', {})}
              checked={showOffline}
              onChange={(e) => setShowOffline(e.currentTarget.checked)}
            />
          </Group>
          {dim && <WorldMap dimension={dim.id} regions={dim.regions} markers={markers} center={center} height='70vh' />}
          <Group gap='xs'>
            {markers.map((m) => (
              <button key={m.id} type='button' className='mcm-chip' onClick={() => setFocus([m.x, m.z])}>
                {m.icon}
                <Text size='sm'>{m.label}</Text>
              </button>
            ))}
          </Group>
          <Text size='xs' c='dimmed'>
            {t('map.help', {})}
          </Text>
        </Stack>
      )}
    </ServerContentContainer>
  );
}
