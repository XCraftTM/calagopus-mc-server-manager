import { faBullhorn, faUsersGear } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Checkbox, Text } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, qk } from '../lib/api.ts';
import { parseFormatted } from '../lib/format.ts';
import { useCan, useOverview, usePlayers, useServerUuid } from '../lib/hooks.ts';
import type { BulkResult, PlayerAction, PlayerSummary } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import FormattedInput, { useMiniMessage } from './FormattedInput.tsx';
import NumberInput, { type NumberValue, numberInRange, toNumber } from './NumberField.tsx';
import { PlayerHead } from './Skin.tsx';

type Kind =
  | 'message'
  | 'title'
  | 'action_bar'
  | 'heal'
  | 'feed'
  | 'clear_effects'
  | 'teleport_to_spawn'
  | 'kick'
  | 'whitelist_add'
  | 'whitelist_remove'
  | 'op'
  | 'deop'
  | 'ban'
  | 'unban'
  | 'freeze'
  | 'unfreeze'
  | 'mute'
  | 'unmute';

const BROADCAST: Kind[] = ['message', 'title', 'action_bar'];
/** Actions on the player's state, which need them online. */
/** Heal, feed and clear effects change offline players' saved data instead. */
const ONLINE_ONLY: Kind[] = ['message', 'title', 'action_bar', 'teleport_to_spawn', 'kick'];
const MODERATION: Kind[] = [
  'kick',
  'whitelist_add',
  'whitelist_remove',
  'op',
  'deop',
  'ban',
  'unban',
  'freeze',
  'unfreeze',
  'mute',
  'unmute',
];
const DANGER: Kind[] = ['kick', 'ban'];
/** Asked about once more with the number of players: hard to take back for a whole list. */
const CONFIRMED: Kind[] = ['kick', 'ban', 'op', 'deop'];

/**
 * One action on many players: selected ones (bulk) or everyone online (broadcast of a message,
 * title or action bar text).
 */
function BulkModal({ opened, onClose, broadcast }: { opened: boolean; onClose: () => void; broadcast: boolean }) {
  const { t } = useExtTranslations();
  const can = useCan();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const miniMessage = useMiniMessage();
  const { data: players } = usePlayers();
  const { data: overview } = useOverview();
  const proxy = !!overview?.info.is_proxy;
  const plugin = !!players?.plugin;
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [search, setSearch] = useState('');
  const [kind, setKind] = useState<Kind>('message');
  const [text, setText] = useState('');
  const [subtitle, setSubtitle] = useState('');
  const [reason, setReason] = useState('');
  // number fields as typed (see NumberField): empty stays empty
  const [minutes, setMinutes] = useState<NumberValue>('');
  const [timing, setTiming] = useState(false);
  const [times, setTimes] = useState<{ in: NumberValue; stay: NumberValue; out: NumberValue }>({
    in: 0.5,
    stay: 3.5,
    out: 1,
  });
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [result, setResult] = useState<BulkResult | null>(null);

  const all = players?.players ?? [];
  const online = all.filter((p) => p.online);
  const shown = useMemo(() => {
    const q = search.trim().toLowerCase();
    return all
      .filter((p) => !q || p.name?.toLowerCase().includes(q) || p.uuid.includes(q))
      .sort((a, b) => Number(b.online) - Number(a.online) || (a.name ?? '').localeCompare(b.name ?? ''));
  }, [all, search]);

  const kinds = (
    [
      'message',
      'title',
      'action_bar',
      'heal',
      'feed',
      'clear_effects',
      'teleport_to_spawn',
      'kick',
      'whitelist_add',
      'whitelist_remove',
      'op',
      'deop',
      'ban',
      'unban',
      'freeze',
      'unfreeze',
      'mute',
      'unmute',
    ] as Kind[]
  ).filter((k) => {
    if (broadcast && !BROADCAST.includes(k)) return false;
    if (MODERATION.includes(k) ? !can.moderate : !can.edit) return false;
    // proxies only talk to and kick players; freezing and muting need the helper
    if (proxy && !['message', 'title', 'action_bar', 'kick'].includes(k)) return false;
    if (!plugin && ['freeze', 'unfreeze', 'mute', 'unmute', 'teleport_to_spawn'].includes(k)) return false;
    return true;
  });

  const targets: PlayerSummary[] = broadcast ? online : all.filter((p) => selected.has(p.uuid));
  const component = (s: string) => parseFormatted(s, { miniMessage });
  const ticks = (s: NumberValue) => Math.round((toNumber(s) ?? 0) * 20);
  // an empty duration means "for good"; anything else has to be a number of minutes
  const minutesValue = toNumber(minutes);
  const minutesOk = minutes === '' || numberInRange(minutes, 1);
  const timesOk = !timing || (['in', 'stay', 'out'] as const).every((k) => numberInRange(times[k], 0, 3600));
  const action = (): PlayerAction => {
    switch (kind) {
      case 'message':
        return { action: 'message', message: component(text) };
      case 'action_bar':
        return { action: 'action_bar', message: component(text) };
      case 'title':
        return {
          action: 'title',
          title: component(text),
          subtitle: subtitle ? component(subtitle) : null,
          ...(timing ? { fade_in: ticks(times.in), stay: ticks(times.stay), fade_out: ticks(times.out) } : {}),
        };
      case 'kick':
        return { action: 'kick', reason: reason || null };
      case 'ban':
        return { action: 'ban', reason: reason || null, duration_minutes: minutesValue };
      case 'freeze':
      case 'unfreeze':
        return { action: 'freeze', enabled: kind === 'freeze' };
      case 'mute':
        return { action: 'mute', enabled: true, minutes: minutesValue };
      case 'unmute':
        return { action: 'mute', enabled: false };
      default:
        return { action: kind } as PlayerAction;
    }
  };
  const needsText = kind === 'message' || kind === 'title' || kind === 'action_bar';
  const offline = ONLINE_ONLY.includes(kind) ? targets.filter((p) => !p.online).length : 0;
  const invalid =
    targets.length === 0 ||
    (needsText && !text.trim()) ||
    (kind === 'title' && !timesOk) ||
    ((kind === 'ban' || kind === 'mute') && !minutesOk);

  const run = async () => {
    if (busy || invalid) return;
    setBusy(true);
    try {
      const r = await api.bulk(
        server,
        targets.map((p) => ({ uuid: p.uuid, name: p.name })),
        action(),
      );
      setResult(r);
      addToast(
        r.failed
          ? t('bulk.partial', { ok: String(r.succeeded), failed: String(r.failed) })
          : t('bulk.done', { count: String(r.succeeded) }),
        r.failed ? 'warning' : 'success',
      );
      client.invalidateQueries({ queryKey: qk(server, 'players') });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(false);
    }
  };

  const toggle = (uuid: string) => {
    const next = new Set(selected);
    if (next.has(uuid)) next.delete(uuid);
    else next.add(uuid);
    setSelected(next);
  };
  const nameOf = (uuid?: string) => all.find((p) => p.uuid === uuid)?.name ?? uuid?.slice(0, 8) ?? '?';

  return (
    <Modal
      className='mcm-root'
      opened={opened}
      onClose={onClose}
      title={broadcast ? t('bulk.broadcastTitle', {}) : t('bulk.title', {})}
      size={broadcast ? 'lg' : 'xl'}
    >
      <div className={broadcast ? '' : 'grid grid-cols-1 md:grid-cols-2 gap-4'}>
        {!broadcast && (
          <Stack gap='xs'>
            <TextInput
              placeholder={t('bulk.search', {})}
              value={search}
              onChange={(e) => setSearch(e.currentTarget.value)}
            />
            <Group gap={6}>
              <Button size='compact-xs' variant='light' onClick={() => setSelected(new Set(online.map((p) => p.uuid)))}>
                {t('bulk.selectOnline', { count: String(online.length) })}
              </Button>
              <Button
                size='compact-xs'
                variant='light'
                onClick={() => setSelected(new Set([...selected, ...shown.map((p) => p.uuid)]))}
              >
                {t('bulk.selectShown', { count: String(shown.length) })}
              </Button>
              <Button size='compact-xs' variant='default' onClick={() => setSelected(new Set())}>
                {t('bulk.selectNone', {})}
              </Button>
            </Group>
            <div className='mcm-bulk-list'>
              {shown.map((p) => (
                <label key={p.uuid} className='mcm-bulk-row'>
                  <Checkbox checked={selected.has(p.uuid)} onChange={() => toggle(p.uuid)} />
                  <span className='relative'>
                    <PlayerHead uuid={p.uuid} name={p.name} texture={p.skin} size={22} />
                    <span className={`mcm-online-dot ${p.online ? 'mcm-online' : ''}`} />
                  </span>
                  <Text size='sm' truncate>
                    {p.name ?? p.uuid.slice(0, 8)}
                  </Text>
                </label>
              ))}
            </div>
          </Stack>
        )}
        <Stack>
          <Text size='sm' c='dimmed'>
            {broadcast
              ? t('bulk.toOnline', { count: String(online.length) })
              : t('bulk.selected', { count: String(targets.length) })}
          </Text>
          <Select
            label={t('bulk.action', {})}
            // inside the dialog: in a portal the list was placed off-screen on phones (and the page zoomed out)
            comboboxProps={{ withinPortal: false }}
            value={kind}
            onChange={(v) => {
              if (v) setKind(v as Kind);
              setResult(null);
            }}
            data={kinds.map((k) => ({ value: k, label: t(`bulk.kinds.${k}` as 'bulk.kinds.message', {}) }))}
          />
          {needsText && (
            <FormattedInput
              label={kind === 'title' ? t('actions.titleText', {}) : t('actions.text', {})}
              value={text}
              onChange={setText}
            />
          )}
          {kind === 'title' && (
            <>
              <FormattedInput label={t('actions.subtitle', {})} value={subtitle} onChange={setSubtitle} />
              <Switch
                label={t('actions.timing', {})}
                checked={timing}
                onChange={(e) => setTiming(e.currentTarget.checked)}
              />
              {timing && (
                <div className='grid grid-cols-3 gap-2'>
                  {(
                    [
                      ['in', 'actions.fadeIn'],
                      ['stay', 'actions.stay'],
                      ['out', 'actions.fadeOut'],
                    ] as const
                  ).map(([k, label]) => (
                    <NumberInput
                      key={k}
                      label={t(label, {})}
                      min={0}
                      max={3600}
                      step={0.5}
                      decimalScale={2}
                      value={times[k]}
                      error={!numberInRange(times[k], 0, 3600)}
                      onChange={(v) => setTimes((x) => ({ ...x, [k]: v }))}
                    />
                  ))}
                </div>
              )}
            </>
          )}
          {(kind === 'kick' || kind === 'ban') && (
            <TextInput
              label={t('actions.reason', {})}
              value={reason}
              maxLength={256}
              onChange={(e) => setReason(e.currentTarget.value)}
            />
          )}
          {(kind === 'ban' || kind === 'mute') && (
            <NumberInput
              label={t('actions.durationMinutes', {})}
              description={t('actions.durationHelp', {})}
              min={1}
              value={minutes}
              error={!minutesOk}
              onChange={setMinutes}
            />
          )}
          {offline > 0 && (
            <Text size='xs' c='yellow'>
              {t('bulk.offlineSkipped', { count: String(offline) })}
            </Text>
          )}
          {result && result.failed > 0 && (
            <div className='mcm-bulk-errors'>
              {result.results
                .filter((r) => !r.ok)
                .map((r) => (
                  <Text key={r.uuid ?? r.name} size='xs'>
                    <b>{r.name ?? nameOf(r.uuid)}</b>: {r.error}
                  </Text>
                ))}
            </div>
          )}
          <Group gap='xs'>
            <Button
              color={DANGER.includes(kind) ? 'red' : undefined}
              leftSection={<FontAwesomeIcon icon={broadcast ? faBullhorn : faUsersGear} />}
              loading={busy}
              disabled={invalid}
              onClick={() => (CONFIRMED.includes(kind) ? setConfirming(true) : void run())}
            >
              {t('bulk.run', { count: String(targets.length) })}
            </Button>
            <Button variant='default' onClick={onClose}>
              {t('common.cancel', {})}
            </Button>
          </Group>
        </Stack>
      </div>
      <ConfirmationModal
        className='mcm-root'
        opened={confirming}
        onClose={() => setConfirming(false)}
        title={t('bulk.confirmTitle', {})}
        confirm={t('bulk.run', { count: String(targets.length) })}
        onConfirmed={async () => {
          await run();
          setConfirming(false);
        }}
      >
        <Stack gap='xs'>
          <Text size='sm'>
            {t('bulk.confirmText', {
              action: t(`bulk.kinds.${kind}` as 'bulk.kinds.message', {}),
              count: String(targets.length),
            })}
          </Text>
          <Text size='xs' c='dimmed' lineClamp={4}>
            {targets.map((p) => p.name ?? p.uuid.slice(0, 8)).join(', ')}
          </Text>
        </Stack>
      </ConfirmationModal>
    </Modal>
  );
}

/** Opens the bulk dialog (`broadcast`: everyone online, messages only). */
export function BulkButton({ broadcast = false, icon = false }: { broadcast?: boolean; icon?: boolean }) {
  const { t } = useExtTranslations();
  const can = useCan();
  const [opened, setOpened] = useState(false);
  if (!can.bulk || !(can.edit || can.moderate)) return null;
  if (broadcast && !can.edit) return null;
  const label = broadcast ? t('bulk.broadcast', {}) : t('bulk.button', {});
  const glyph = broadcast ? faBullhorn : faUsersGear;
  return (
    <>
      {icon ? (
        <Tooltip label={label}>
          <ActionIcon variant='light' size='input-xs' aria-label={label} onClick={() => setOpened(true)}>
            <FontAwesomeIcon icon={glyph} />
          </ActionIcon>
        </Tooltip>
      ) : (
        <Button variant='light' leftSection={<FontAwesomeIcon icon={glyph} />} onClick={() => setOpened(true)}>
          {label}
        </Button>
      )}
      {opened && <BulkModal opened={opened} onClose={() => setOpened(false)} broadcast={broadcast} />}
    </>
  );
}
