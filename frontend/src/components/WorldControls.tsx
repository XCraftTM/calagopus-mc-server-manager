import {
  faBorderAll,
  faCloud,
  faCloudBolt,
  faCloudRain,
  faEarthEurope,
  faFloppyDisk,
  faImage,
  faLocationDot,
  faMoon,
  faSun,
  faTrash,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Divider from '@/elements/layout/Divider.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, qk } from '../lib/api.ts';
import { useServerUuid } from '../lib/hooks.ts';
import type { WorldAction, WorldBorder } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import NumberInput from './NumberField.tsx';

/** In-game clock: tick 0 is 06:00. */
function clock(ticks: number) {
  const minutes = Math.floor(((ticks / 1000 + 6) % 24) * 60);
  return `${String(Math.floor(minutes / 60)).padStart(2, '0')}:${String(minutes % 60).padStart(2, '0')}`;
}

const TIMES = [
  { value: 'day', icon: faSun },
  { value: 'noon', icon: faSun },
  { value: 'night', icon: faMoon },
  { value: 'midnight', icon: faMoon },
] as const;
const WEATHERS = [
  { value: 'clear', icon: faCloud },
  { value: 'rain', icon: faCloudRain },
  { value: 'thunder', icon: faCloudBolt },
] as const;

type Num = number | '';
const num = (v: string | number) => (v === '' ? '' : Number(v));

/** Scales any image the browser can read to the 64×64 PNG the game shows. */
async function iconPng(file: File): Promise<string> {
  const url = URL.createObjectURL(file);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const i = new Image();
      i.onload = () => resolve(i);
      i.onerror = reject;
      i.src = url;
    });
    const canvas = document.createElement('canvas');
    canvas.width = 64;
    canvas.height = 64;
    const ctx = canvas.getContext('2d')!;
    // cover: crop to a square from the middle
    const side = Math.min(img.naturalWidth, img.naturalHeight);
    ctx.imageSmoothingEnabled = side > 64;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, 0, 0, 64, 64);
    return canvas.toDataURL('image/png').split(',')[1];
  } finally {
    URL.revokeObjectURL(url);
  }
}

/**
 * Time, weather, world spawn and world border (`part='world'`, the World Manager), or the server
 * icon (`part='icon'`, Quick Settings).
 */
export default function WorldControls({ part }: { part: 'world' | 'icon' }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const key = qk(server, 'world');
  const { data, isLoading, error } = useQuery({
    queryKey: key,
    queryFn: () => api.world(server),
    refetchInterval: 10_000,
  });
  const [busy, setBusy] = useState<string | null>(null);
  const [spawn, setSpawn] = useState<{ x: Num; y: Num; z: Num }>({ x: '', y: '', z: '' });
  const [border, setBorder] = useState<Record<keyof WorldBorder, Num> & { seconds: Num }>({
    center_x: '',
    center_z: '',
    size: '',
    damage_per_block: '',
    safe_zone: '',
    warning_blocks: '',
    warning_time: '',
    seconds: 0,
  });
  const [iconVersion, setIconVersion] = useState(() => Date.now());
  const fileRef = useRef<HTMLInputElement>(null);
  const loaded = useRef(false);

  // fill the forms once (later refreshes must not overwrite what is being typed)
  useEffect(() => {
    if (!data || loaded.current) return;
    loaded.current = true;
    if (data.spawn) setSpawn(data.spawn);
    if (data.border) setBorder({ ...data.border, seconds: 0 });
  }, [data]);

  const act = async (id: string, action: WorldAction) => {
    setBusy(id);
    try {
      const r = await api.worldAction(server, action);
      addToast(r.live ? t('quick.world.applied', {}) : t('quick.world.saved', {}), 'success');
      await client.invalidateQueries({ queryKey: key });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(null);
    }
  };

  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{httpErrorToHuman(error)}</Alert>;

  const borderChanges = (): WorldAction | null => {
    const current = data.border;
    const out: Record<string, number> = {};
    for (const k of [
      'center_x',
      'center_z',
      'size',
      'damage_per_block',
      'safe_zone',
      'warning_blocks',
      'warning_time',
    ] as const) {
      const v = border[k];
      if (v !== '' && (!current || current[k] !== v)) out[k] = v;
    }
    if (Object.keys(out).length === 0) return null;
    return {
      action: 'border',
      ...out,
      ...(out.size !== undefined && border.seconds ? { seconds: Number(border.seconds) } : {}),
    };
  };
  const borderAction = borderChanges();

  return (
    <TitleCard
      title={part === 'icon' ? t('quick.world.icon', {}) : t('quick.world.title', {})}
      icon={<FontAwesomeIcon icon={part === 'icon' ? faImage : faEarthEurope} />}
      rightSection={
        part === 'world' ? (
          <Badge variant='light' color={data.source === 'live' ? 'green' : 'gray'}>
            {data.source === 'live' ? t('quick.world.live', {}) : t('quick.world.files', {})}
          </Badge>
        ) : undefined
      }
    >
      <Stack>
        {part === 'world' && (
          <>
            <div className='grid grid-cols-1 md:grid-cols-2 gap-4'>
              <Stack gap='xs'>
                <Group gap='xs'>
                  <Text fw={600}>{t('quick.world.time', {})}</Text>
                  {data.time !== null && (
                    <Text size='sm' c='dimmed'>
                      {t('quick.world.timeNow', { time: clock(data.time) })}
                    </Text>
                  )}
                </Group>
                <Group gap='xs'>
                  {TIMES.map((x) => (
                    <Button
                      key={x.value}
                      size='xs'
                      variant='default'
                      leftSection={<FontAwesomeIcon icon={x.icon} />}
                      disabled={!data.running}
                      loading={busy === `time:${x.value}`}
                      onClick={() => void act(`time:${x.value}`, { action: 'time', value: x.value })}
                    >
                      {t(`quick.world.times.${x.value}`, {})}
                    </Button>
                  ))}
                </Group>
              </Stack>
              <Stack gap='xs'>
                <Group gap='xs'>
                  <Text fw={600}>{t('quick.world.weather', {})}</Text>
                  {data.weather && (
                    <Text size='sm' c='dimmed'>
                      {t('quick.world.weatherNow', { weather: t(`quick.world.weathers.${data.weather}`, {}) })}
                    </Text>
                  )}
                </Group>
                <Group gap='xs'>
                  {WEATHERS.map((x) => (
                    <Button
                      key={x.value}
                      size='xs'
                      variant={data.weather === x.value ? 'light' : 'default'}
                      leftSection={<FontAwesomeIcon icon={x.icon} />}
                      disabled={!data.running}
                      loading={busy === `weather:${x.value}`}
                      onClick={() => void act(`weather:${x.value}`, { action: 'weather', value: x.value })}
                    >
                      {t(`quick.world.weathers.${x.value}`, {})}
                    </Button>
                  ))}
                </Group>
              </Stack>
            </div>
            {!data.running && (
              <Text size='xs' c='dimmed'>
                {t('quick.world.needsRunning', {})}
              </Text>
            )}

            <Divider />
            <Stack gap='xs'>
              <Text fw={600}>{t('quick.world.spawn', {})}</Text>
              <Text size='xs' c='dimmed'>
                {t('quick.world.spawnHelp', {})}
              </Text>
              <div className='grid grid-cols-3 gap-2'>
                {(['x', 'y', 'z'] as const).map((k) => (
                  <NumberInput
                    key={k}
                    label={k.toUpperCase()}
                    value={spawn[k]}
                    allowDecimal={false}
                    onChange={(v) => setSpawn({ ...spawn, [k]: num(v) })}
                  />
                ))}
              </div>
              <Button
                className='w-fit!'
                leftSection={<FontAwesomeIcon icon={faLocationDot} />}
                disabled={spawn.x === '' || spawn.y === '' || spawn.z === ''}
                loading={busy === 'spawn'}
                onClick={() =>
                  void act('spawn', { action: 'spawn', x: Number(spawn.x), y: Number(spawn.y), z: Number(spawn.z) })
                }
              >
                {t('quick.world.setSpawn', {})}
              </Button>
            </Stack>

            <Divider />
            <Stack gap='xs'>
              <Text fw={600}>{t('quick.world.border', {})}</Text>
              <div className='grid grid-cols-2 md:grid-cols-4 gap-2'>
                <NumberInput
                  label={t('quick.world.centerX', {})}
                  value={border.center_x}
                  onChange={(v) => setBorder({ ...border, center_x: num(v) })}
                />
                <NumberInput
                  label={t('quick.world.centerZ', {})}
                  value={border.center_z}
                  onChange={(v) => setBorder({ ...border, center_z: num(v) })}
                />
                <NumberInput
                  label={t('quick.world.size', {})}
                  min={1}
                  max={59999968}
                  value={border.size}
                  onChange={(v) => setBorder({ ...border, size: num(v) })}
                />
                <NumberInput
                  label={t('quick.world.seconds', {})}
                  min={0}
                  allowDecimal={false}
                  disabled={!data.running}
                  value={border.seconds}
                  onChange={(v) => setBorder({ ...border, seconds: num(v) })}
                />
                <NumberInput
                  label={t('quick.world.damage', {})}
                  min={0}
                  decimalScale={3}
                  value={border.damage_per_block}
                  onChange={(v) => setBorder({ ...border, damage_per_block: num(v) })}
                />
                <NumberInput
                  label={t('quick.world.buffer', {})}
                  min={0}
                  value={border.safe_zone}
                  onChange={(v) => setBorder({ ...border, safe_zone: num(v) })}
                />
                <NumberInput
                  label={t('quick.world.warningBlocks', {})}
                  min={0}
                  allowDecimal={false}
                  value={border.warning_blocks}
                  onChange={(v) => setBorder({ ...border, warning_blocks: num(v) })}
                />
                <NumberInput
                  label={t('quick.world.warningTime', {})}
                  min={0}
                  allowDecimal={false}
                  value={border.warning_time}
                  onChange={(v) => setBorder({ ...border, warning_time: num(v) })}
                />
              </div>
              <Group gap='xs'>
                <Button
                  leftSection={<FontAwesomeIcon icon={faBorderAll} />}
                  disabled={!borderAction}
                  loading={busy === 'border'}
                  onClick={() => {
                    if (borderAction) void act('border', borderAction);
                  }}
                >
                  {t('quick.world.setBorder', {})}
                </Button>
                {borderAction && data.border && (
                  <Button variant='default' onClick={() => setBorder({ ...data.border!, seconds: 0 })}>
                    {t('common.reset', {})}
                  </Button>
                )}
              </Group>
            </Stack>
          </>
        )}
        {part === 'icon' && (
          <Stack gap='xs'>
            <Group gap='md' wrap='nowrap'>
              <span className='mcm-server-icon'>
                {data.icon ? (
                  <img src={api.iconUrl(server, iconVersion)} alt='' width={64} height={64} />
                ) : (
                  <FontAwesomeIcon icon={faImage} />
                )}
              </span>
              <Stack gap={6}>
                <Text size='xs' c='dimmed'>
                  {t('quick.world.iconHelp', {})}
                </Text>
                <Group gap='xs'>
                  <Button
                    size='xs'
                    leftSection={<FontAwesomeIcon icon={faFloppyDisk} />}
                    loading={busy === 'icon'}
                    onClick={() => fileRef.current?.click()}
                  >
                    {t('quick.world.upload', {})}
                  </Button>
                  {data.icon && (
                    <Button
                      size='xs'
                      variant='default'
                      color='red'
                      leftSection={<FontAwesomeIcon icon={faTrash} />}
                      loading={busy === 'icon-remove'}
                      onClick={async () => {
                        setBusy('icon-remove');
                        try {
                          const r = await api.deleteIcon(server);
                          addToast(
                            `${t('quick.world.iconRemoved', {})}${r.restart ? ` ${t('quick.world.iconRestart', {})}` : ''}`,
                            'success',
                          );
                          await client.invalidateQueries({ queryKey: key });
                        } catch (e) {
                          addToast(httpErrorToHuman(e), 'error');
                        } finally {
                          setBusy(null);
                        }
                      }}
                    >
                      {t('quick.world.removeIcon', {})}
                    </Button>
                  )}
                </Group>
              </Stack>
            </Group>
            <input
              ref={fileRef}
              type='file'
              accept='image/*'
              hidden
              onChange={async (e) => {
                const file = e.currentTarget.files?.[0];
                e.currentTarget.value = '';
                if (!file) return;
                setBusy('icon');
                try {
                  const r = await api.setIcon(server, await iconPng(file));
                  addToast(
                    `${t('quick.world.iconSaved', {})}${r.restart ? ` ${t('quick.world.iconRestart', {})}` : ''}`,
                    'success',
                  );
                  setIconVersion(Date.now());
                  await client.invalidateQueries({ queryKey: key });
                } catch (err) {
                  addToast(httpErrorToHuman(err), 'error');
                } finally {
                  setBusy(null);
                }
              }}
            />
          </Stack>
        )}
      </Stack>
    </TitleCard>
  );
}
