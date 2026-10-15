import { faArrowUpRightFromSquare, faLocationDot, faXmark } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Progress, Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import { z } from 'zod';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Switch from '@/elements/input/Switch.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { useUserSetting } from '@/lib/userSettings.ts';
import { api, qk } from '../lib/api.ts';
import { useLangFns } from '../lib/gameData.ts';
import { useCan, useOverview, usePlayer, usePlayerMutations, usePlayers, useServerUuid } from '../lib/hooks.ts';
import { useLiveStream } from '../lib/stream.ts';
import type { PlayerSummary } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

import { PlayerHead } from './Skin.tsx';
import StatBars from './StatBars.tsx';
import TeleportForm, { type TeleportTarget } from './TeleportForm.tsx';
import WorldMap, { type MapMarker } from './WorldMap.tsx';

/** The `positions` stream topic: online players several times a second. */
interface LivePositions {
  players: { uuid: string; pos: [number, number, number]; yaw: number | null; dimension: string | null }[];
  live: boolean;
}

const BOOL = z.boolean();

/** Selected player: position and vitals, with teleport (target picked on the map or typed in). */
function PlayerPanel({
  player,
  dimensions,
  target,
  setTarget,
  teleporting,
  setTeleporting,
  onClose,
}: {
  player: PlayerSummary;
  dimensions: string[];
  target: TeleportTarget;
  setTarget: (t: TeleportTarget) => void;
  teleporting: boolean;
  setTeleporting: (v: boolean) => void;
  onClose: () => void;
}) {
  const { t } = useExtTranslations();
  const names = useLangFns();
  const server = useServerUuid();
  const navigate = useNavigate();
  const can = useCan();
  const m = usePlayerMutations(player.uuid, player.name);
  // the full player data (also for offline players), refreshed like on the player page
  const { data: detail } = usePlayer(player.uuid);
  const view = detail?.data ?? null;
  const pos = view?.pos ?? player.pos;

  return (
    <div className='mcm-map-panel-inner'>
      <Group justify='space-between' wrap='nowrap'>
        <Group gap='sm' wrap='nowrap' className='min-w-0'>
          <PlayerHead uuid={player.uuid} name={player.name} texture={player.skin} size={40} />
          <div className='min-w-0'>
            <Text fw={700} truncate>
              {player.name ?? player.uuid.slice(0, 8)}
            </Text>
            {player.online ? (
              <Badge color='green' size='sm'>
                {t('players.online', {})}
              </Badge>
            ) : (
              <Badge color='gray' size='sm' variant='light'>
                {t('players.offline', {})}
              </Badge>
            )}
          </div>
        </Group>
        <ActionIcon variant='subtle' onClick={onClose} aria-label={t('common.close', {})}>
          <FontAwesomeIcon icon={faXmark} />
        </ActionIcon>
      </Group>

      <div className='mcm-map-panel-section'>
        <Text size='xs' c='dimmed'>
          {(view?.dimension ?? player.dimension) ? names.dimension(view?.dimension ?? player.dimension!) : '—'}
        </Text>
        <Text size='lg' fw={700} ff='monospace'>
          {pos ? pos.map((v) => Math.floor(v)).join(' / ') : '—'}
        </Text>
      </div>

      {view && (
        <div className='mcm-map-panel-hud'>
          <StatBars
            view={view}
            editable={can.edit && !!detail?.editable}
            onChange={(p) => {
              m.update(p).catch(() => undefined);
            }}
          />
        </div>
      )}

      <Group gap='xs' grow>
        <Button
          variant='default'
          size='xs'
          leftSection={<FontAwesomeIcon icon={faArrowUpRightFromSquare} />}
          onClick={() => navigate(`/server/${server}/minecraft/players/${player.uuid}`)}
        >
          {t('map.openPlayer', {})}
        </Button>
        {can.edit && (
          <Button
            size='xs'
            variant={teleporting ? 'filled' : 'light'}
            leftSection={<FontAwesomeIcon icon={faLocationDot} />}
            onClick={() => setTeleporting(!teleporting)}
          >
            {t('location.teleport', {})}
          </Button>
        )}
      </Group>

      {teleporting && can.edit && (
        <div className='mcm-map-panel-section'>
          <TeleportForm
            target={target}
            setTarget={setTarget}
            dimensions={dimensions}
            onTeleport={(loc) =>
              m.update({ location: loc }).then(() => {
                setTeleporting(false);
              })
            }
          />
        </div>
      )}
    </div>
  );
}

/** Fresh worlds: the plugin generates the spawn area (view distance) so the map has something to show. */
function usePregeneration(enabled: boolean) {
  const server = useServerUuid();
  const client = useQueryClient();
  const started = useRef(false);
  const { data } = useQuery({
    queryKey: qk(server, 'pregen'),
    queryFn: () => api.pregenStatus(server),
    enabled,
    refetchInterval: (q) => (q.state.data?.running ? 1500 : false),
  });
  useEffect(() => {
    if (!data || started.current) return;
    if (data.eligible && !data.running && data.total === 0) {
      started.current = true;
      api
        .pregenStart(server)
        .then((s) => client.setQueryData(qk(server, 'pregen'), s))
        .catch(() => undefined);
    }
  }, [data, server, client]);
  const wasRunning = useRef(false);
  useEffect(() => {
    if (data?.running) wasRunning.current = true;
    else if (wasRunning.current) {
      wasRunning.current = false;
      // give the server a moment to write the region files
      window.setTimeout(() => client.invalidateQueries({ queryKey: qk(server, 'map') }), 2000);
    }
  }, [data?.running, client, server]);
  return data?.running ? data : null;
}

export default function MapView() {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const names = useLangFns();
  const can = useCan();
  const {
    data: index,
    isLoading,
    error,
  } = useQuery({ queryKey: qk(server, 'map'), queryFn: () => api.map(server), refetchInterval: 60_000 });
  const { data: players } = usePlayers();
  const { data: overview } = useOverview();
  const [dimension, setDimension] = useState<string | null>(null);
  const [showOffline, setShowOffline] = useUserSetting('dev.xcrafttm.mcmanager::map_show_offline', BOOL, false);
  const [focus, setFocus] = useState<[number, number] | undefined>(undefined);
  const [selected, setSelected] = useState<string | null>(null);
  // the player list, the selected player and, several times a second, where everybody is
  useLiveStream(server, ['players', 'positions', ...(selected ? [`player:${selected}`] : [])]);
  // only the stream fills this (no request of its own)
  const { data: positions } = useQuery<LivePositions | null>({
    queryKey: qk(server, 'positions'),
    queryFn: () => null,
    enabled: false,
  });
  const [teleporting, setTeleporting] = useState(false);
  const [target, setTarget] = useState<TeleportTarget>({ dimension: 'minecraft:overworld', x: 0, y: '', z: 0 });
  const pregen = usePregeneration(!!index?.enabled);

  useEffect(() => {
    if (!dimension && index?.dimensions.length) setDimension(index.dimensions[0].id);
  }, [index, dimension]);

  const dim = index?.dimensions.find((d) => d.id === dimension) ?? null;
  const spawn = index?.worlds?.find((w) => w.dimension === dimension)?.spawn;
  const dims = overview?.info.layout?.dimensions.map((d) => d.id) ?? index?.dimensions.map((d) => d.id) ?? [];

  const select = (p: PlayerSummary) => {
    setSelected(p.uuid);
    setTeleporting(false);
    if (p.pos)
      setTarget({ dimension: p.dimension ?? dimension ?? 'minecraft:overworld', x: p.pos[0], y: '', z: p.pos[2] });
  };

  const allPlayers = useMemo(() => {
    // the fast positions win over the player list's
    const live = new Map((positions?.players ?? []).map((p) => [p.uuid, p]));
    const online = (players?.players ?? [])
      .map((p) => {
        const at = p.online ? live.get(p.uuid) : undefined;
        return at ? { ...p, pos: at.pos, yaw: at.yaw ?? p.yaw, dimension: at.dimension ?? p.dimension } : p;
      })
      .filter((p) => p.online && p.pos);
    const onlineIds = new Set(online.map((p) => p.uuid));
    // without the plugin, online players have no live position: show where they were last saved
    const onlineWithout = new Set((players?.players ?? []).filter((p) => p.online && !p.pos).map((p) => p.uuid));
    const offline: PlayerSummary[] = (index?.saved_positions ?? [])
      .filter((s) => !onlineIds.has(s.uuid) && (showOffline || onlineWithout.has(s.uuid)))
      .map((s) => {
        const known = players?.players.find((p) => p.uuid === s.uuid);
        return {
          ...(known ?? ({} as PlayerSummary)),
          uuid: s.uuid,
          name: known?.name ?? s.name,
          skin: known?.skin ?? null,
          pos: s.pos,
          dimension: s.dimension,
          online: onlineWithout.has(s.uuid),
          savedPosition: true,
          yaw: null,
          health: known?.health ?? null,
          food: known?.food ?? null,
          xp_level: known?.xp_level ?? null,
          max_health: known?.max_health ?? null,
        } as PlayerSummary & { savedPosition?: boolean };
      });
    return [...offline, ...online];
  }, [players, positions, index, showOffline]);

  const markers: MapMarker[] = useMemo(
    () =>
      allPlayers
        .filter((p) => p.pos && p.dimension === dimension)
        .map((p) => ({
          id: p.uuid,
          x: p.pos![0],
          z: p.pos![2],
          yaw: p.online ? p.yaw : null,
          label:
            (p as { savedPosition?: boolean }).savedPosition && p.online
              ? `${p.name ?? p.uuid} · ${t('map.lastSaved', {})}`
              : (p.name ?? p.uuid),
          highlight: p.online || p.uuid === selected,
          icon: (
            <PlayerHead
              uuid={p.uuid}
              name={p.name}
              texture={p.skin}
              size={24}
              className={p.online ? '' : 'mcm-offline-head'}
            />
          ),
          onClick: () => select(p),
        })),
    [allPlayers, dimension, selected, t],
  );
  const selectedPlayer = allPlayers.find((p) => p.uuid === selected) ?? null;

  // pick a starting point once per dimension (live positions must not drag the view around)
  const [initial, setInitial] = useState<{ dimension: string; at: [number, number] } | null>(null);
  useEffect(() => {
    if (!dimension || initial?.dimension === dimension || (!markers.length && !spawn && !players)) return;
    const at: [number, number] = markers[0] ? [markers[0].x, markers[0].z] : spawn ? [spawn[0], spawn[2]] : [0, 0];
    setInitial({ dimension, at });
    setFocus(undefined);
  }, [dimension, markers, spawn, players, initial]);
  const center: [number, number] | undefined = focus ?? (initial?.dimension === dimension ? initial.at : undefined);

  if (isLoading) return <Spinner.Centered />;
  if (error || !index) return <Alert color='red'>{t('map.unavailable', {})}</Alert>;
  if (!index.enabled) return <Alert color='gray'>{t('map.disabled', {})}</Alert>;

  return (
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
      {pregen && (
        <Alert color='blue' title={t('map.pregenTitle', {})}>
          <Stack gap={6}>
            <Text size='sm'>{t('map.pregenText', { radius: String(pregen.radius) })}</Text>
            <Progress value={pregen.total ? (pregen.done / pregen.total) * 100 : 0} animated />
            <Text size='xs' c='dimmed'>{`${pregen.done} / ${pregen.total}`}</Text>
          </Stack>
        </Alert>
      )}
      <div className='mcm-map-wrap'>
        {dim && (
          <WorldMap
            dimension={dim.id}
            regions={dim.regions}
            markers={markers}
            center={center}
            height='70vh'
            onPick={
              teleporting && can.edit
                ? (x, z) => setTarget({ dimension: dim.id, x: Math.floor(x) + 0.5, y: '', z: Math.floor(z) + 0.5 })
                : undefined
            }
            pickLabel={t('location.pick', {})}
          />
        )}
        <div className={`mcm-map-panel ${selectedPlayer ? 'mcm-map-panel-open' : ''}`} aria-hidden={!selectedPlayer}>
          {selectedPlayer && (
            <PlayerPanel
              player={selectedPlayer}
              dimensions={dims}
              target={target}
              setTarget={setTarget}
              teleporting={teleporting}
              setTeleporting={setTeleporting}
              onClose={() => {
                setSelected(null);
                setTeleporting(false);
              }}
            />
          )}
        </div>
      </div>
      <Group gap='xs'>
        {markers.map((m) => (
          <button
            key={m.id}
            type='button'
            className={`mcm-chip ${m.id === selected ? 'mcm-chip-active' : ''}`}
            onClick={() => {
              setFocus([m.x, m.z]);
              m.onClick?.();
            }}
          >
            {m.icon}
            <Text size='sm'>{m.label}</Text>
          </button>
        ))}
      </Group>
      <Text size='xs' c='dimmed'>
        {t('map.help', {})}
      </Text>
    </Stack>
  );
}
