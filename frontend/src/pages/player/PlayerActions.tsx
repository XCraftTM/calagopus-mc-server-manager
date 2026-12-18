import {
  faBan,
  faBolt,
  faBowlFood,
  faCommentDots,
  faCrown,
  faDoorOpen,
  faFlask,
  faGavel,
  faHandSparkles,
  faHeading,
  faHeartPulse,
  faHouse,
  faListCheck,
  faLocationArrow,
  faNetworkWired,
  faSkull,
  faSnowflake,
  faUnlock,
  faVolumeXmark,
  faWindowMinimize,
  type IconDefinition,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { type ReactNode, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import FormattedInput, { useMiniMessage } from '../../components/FormattedInput.tsx';
import FormFooter from '../../components/FormFooter.tsx';
import NumberInput, { type NumberValue, numberInRange, toNumber } from '../../components/NumberField.tsx';
import { api, qk } from '../../lib/api.ts';
import { parseFormatted } from '../../lib/format.ts';
import { useCan, usePlayers, useServerUuid } from '../../lib/hooks.ts';
import type { PlayerAction, PlayerDetail } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

type Dialog =
  | 'kick'
  | 'ban'
  | 'ban_ip'
  | 'message'
  | 'action_bar'
  | 'title'
  | 'teleport_to_player'
  | 'mute'
  | 'send_to_server'
  | 'kill';

/** What the actions need to know about a player (from their page or the list). */
export interface ActionTarget {
  uuid: string;
  name: string | null;
  online: boolean;
  proxy: boolean;
  plugin: boolean;
  banned: boolean;
  opped: boolean;
  whitelisted: boolean;
  /** unknown in the list (undefined): freeze/mute are offered on the player's page only */
  frozen?: boolean;
  muted?: boolean;
}

export type ActionGroup = 'communication' | 'health' | 'movement' | 'access' | 'restrictions' | 'punishments';

export interface ActionDef {
  id: string;
  section: 'player' | 'moderation';
  group: ActionGroup;
  icon: IconDefinition;
  label: string;
  danger?: boolean;
  disabled?: boolean;
  /** why it is disabled, shown on hover */
  reason?: string;
  /** frequent ones go on the top level of the list's menu */
  quick?: boolean;
  run: () => void;
}

export const GROUPS: { section: 'player' | 'moderation'; group: ActionGroup }[] = [
  { section: 'player', group: 'communication' },
  { section: 'player', group: 'health' },
  { section: 'player', group: 'movement' },
  { section: 'moderation', group: 'access' },
  { section: 'moderation', group: 'restrictions' },
  { section: 'moderation', group: 'punishments' },
];

export function targetFromDetail(detail: PlayerDetail): ActionTarget {
  const live = detail.live ?? {};
  return {
    uuid: detail.summary.uuid,
    name: detail.summary.name,
    online: detail.online_state === 'online',
    proxy: !!live.proxy,
    plugin: !!detail.plugin,
    banned: !!detail.summary.banned,
    opped: detail.summary.op_level !== null,
    whitelisted: detail.summary.whitelisted,
    frozen: !!(detail.frozen ?? live.frozen),
    muted: !!(detail.muted ?? live.muted),
  };
}

/** Seconds of a number field as game ticks; nothing for an empty (or half-typed) field. */
const ticks = (seconds: NumberValue) => {
  const s = toNumber(seconds);
  return s === null ? undefined : Math.round(s * 20);
};

/**
 * Player actions with their dialogs, for any player: the player's page shows them as grouped
 * buttons, the player list as a menu. Render `modal` once where the hook is used.
 */
export function usePlayerActions() {
  const { t } = useExtTranslations();
  const can = useCan();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const { data: players } = usePlayers();
  const miniMessage = useMiniMessage();
  const [target, setTarget] = useState<ActionTarget | null>(null);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [text, setText] = useState('');
  const [subtitle, setSubtitle] = useState('');
  const [timing, setTiming] = useState(false);
  // number fields as typed (see NumberField): empty stays empty
  const [times, setTimes] = useState<{ in: NumberValue; stay: NumberValue; out: NumberValue }>({
    in: 0.5,
    stay: 3.5,
    out: 1,
  });
  const [minutes, setMinutes] = useState<NumberValue>('');
  const [choice, setChoice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // op and deop ask first: one click on the wrong row hands out (or takes) full control of the server
  const [asking, setAsking] = useState<{ tg: ActionTarget; action: 'op' | 'deop' } | null>(null);
  // one action at a time: a second click (or Enter) while the first is on its way does nothing
  const running = useRef(false);

  const run = async (tg: ActionTarget, action: PlayerAction) => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    try {
      const r = await api.action(server, tg.uuid, tg.name, action);
      const key =
        r.channel === 'plugin'
          ? 'toast.appliedLive'
          : r.channel === 'file'
            ? 'toast.appliedFile'
            : 'toast.appliedConsole';
      addToast(t(key as 'toast.appliedLive', {}), 'success');
      setDialog(null);
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      running.current = false;
      setBusy(false);
      client.invalidateQueries({ queryKey: qk(server, 'player', tg.uuid) });
      client.invalidateQueries({ queryKey: qk(server, 'players') });
    }
  };

  const open = (tg: ActionTarget, d: Dialog) => {
    setTarget(tg);
    setText('');
    setSubtitle('');
    setMinutes('');
    setChoice(null);
    setDialog(d);
  };

  /** Everything this user may do to the player, in display order. */
  const actions = (tg: ActionTarget): ActionDef[] => {
    const out: ActionDef[] = [];
    const add = (def: Omit<ActionDef, 'id'> & { id?: string }) => out.push({ id: def.label, ...def });
    const off = !tg.online;
    const needsOnline = off ? t('actions.needsOnline', {}) : undefined;
    if (can.edit) {
      add({
        section: 'player',
        group: 'communication',
        icon: faCommentDots,
        label: t('actions.message', {}),
        disabled: off,
        reason: needsOnline,
        quick: true,
        run: () => open(tg, 'message'),
      });
      add({
        section: 'player',
        group: 'communication',
        icon: faHeading,
        label: t('actions.showTitle', {}),
        disabled: off,
        reason: needsOnline,
        quick: true,
        run: () => open(tg, 'title'),
      });
      add({
        section: 'player',
        group: 'communication',
        icon: faWindowMinimize,
        label: t('actions.actionBar', {}),
        disabled: off,
        reason: needsOnline,
        run: () => open(tg, 'action_bar'),
      });
      if (!tg.proxy) {
        add({
          section: 'player',
          group: 'health',
          icon: faHeartPulse,
          label: t('actions.heal', {}),
          // offline: changes the saved data
          disabled: false,
          run: () => void run(tg, { action: 'heal' }),
        });
        add({
          section: 'player',
          group: 'health',
          icon: faBowlFood,
          label: t('actions.feed', {}),
          // offline: changes the saved data
          disabled: false,
          run: () => void run(tg, { action: 'feed' }),
        });
        add({
          section: 'player',
          group: 'health',
          icon: faFlask,
          label: t('actions.clearEffects', {}),
          // offline: changes the saved data
          disabled: false,
          run: () => void run(tg, { action: 'clear_effects' }),
        });
        add({
          section: 'player',
          group: 'health',
          icon: faSkull,
          label: t('actions.kill', {}),
          danger: true,
          disabled: off,
          reason: needsOnline,
          run: () => open(tg, 'kill'),
        });
        add({
          section: 'player',
          group: 'movement',
          icon: faLocationArrow,
          label: t('actions.teleportToPlayer', {}),
          disabled: off,
          reason: needsOnline,
          run: () => open(tg, 'teleport_to_player'),
        });
        add({
          section: 'player',
          group: 'movement',
          icon: faHouse,
          label: t('actions.teleportToSpawn', {}),
          disabled: off || !tg.plugin,
          reason: needsOnline ?? (tg.plugin ? undefined : t('actions.needsHelper', {})),
          run: () => void run(tg, { action: 'teleport_to_spawn' }),
        });
        add({
          section: 'player',
          group: 'movement',
          icon: faBolt,
          label: t('actions.strike', {}),
          disabled: off,
          reason: needsOnline,
          run: () => void run(tg, { action: 'strike' }),
        });
      } else {
        add({
          section: 'player',
          group: 'movement',
          icon: faNetworkWired,
          label: t('actions.sendToServer', {}),
          disabled: off,
          reason: needsOnline,
          run: () => open(tg, 'send_to_server'),
        });
      }
    }
    if (can.moderate) {
      if (!tg.proxy) {
        add({
          section: 'moderation',
          group: 'access',
          icon: faListCheck,
          label: tg.whitelisted ? t('actions.whitelistRemove', {}) : t('actions.whitelistAdd', {}),
          quick: true,
          run: () => void run(tg, { action: tg.whitelisted ? 'whitelist_remove' : 'whitelist_add' }),
        });
        add({
          section: 'moderation',
          group: 'access',
          icon: faCrown,
          label: tg.opped ? t('actions.deop', {}) : t('actions.op', {}),
          quick: true,
          run: () => setAsking({ tg, action: tg.opped ? 'deop' : 'op' }),
        });
      }
      if (tg.plugin && !tg.proxy && tg.frozen !== undefined) {
        add({
          section: 'moderation',
          group: 'restrictions',
          icon: faSnowflake,
          label: tg.frozen ? t('actions.unfreeze', {}) : t('actions.freeze', {}),
          run: () => void run(tg, { action: 'freeze', enabled: !tg.frozen }),
        });
        add({
          section: 'moderation',
          group: 'restrictions',
          icon: faVolumeXmark,
          label: tg.muted ? t('actions.unmute', {}) : t('actions.mute', {}),
          run: () => (tg.muted ? void run(tg, { action: 'mute', enabled: false }) : open(tg, 'mute')),
        });
      }
      add({
        section: 'moderation',
        group: 'punishments',
        icon: faDoorOpen,
        label: t('actions.kick', {}),
        disabled: off,
        reason: needsOnline,
        quick: true,
        run: () => open(tg, 'kick'),
      });
      if (!tg.proxy) {
        add(
          tg.banned
            ? {
                section: 'moderation',
                group: 'punishments',
                icon: faUnlock,
                label: t('actions.unban', {}),
                quick: true,
                run: () => void run(tg, { action: 'unban' }),
              }
            : {
                section: 'moderation',
                group: 'punishments',
                icon: faBan,
                label: t('actions.ban', {}),
                danger: true,
                quick: true,
                run: () => open(tg, 'ban'),
              },
        );
        add({
          section: 'moderation',
          group: 'punishments',
          icon: faBan,
          label: t('actions.banIp', {}),
          danger: true,
          disabled: off,
          reason: needsOnline,
          run: () => open(tg, 'ban_ip'),
        });
      }
    }
    return out;
  };

  const component = (s: string) => parseFormatted(s, { miniMessage });
  // an empty duration means "for good"; anything else has to be a number of minutes
  const minutesValue = toNumber(minutes);
  const minutesOk = minutes === '' || numberInRange(minutes, 1);
  const timesOk = !timing || (['in', 'stay', 'out'] as const).every((k) => numberInRange(times[k], 0, 3600));
  const invalid =
    ((dialog === 'ban' || dialog === 'mute') && !minutesOk) ||
    (dialog === 'title' && !timesOk) ||
    ((dialog === 'message' || dialog === 'action_bar' || dialog === 'title') && !text) ||
    ((dialog === 'teleport_to_player' || dialog === 'send_to_server') && !choice);
  const submit = () => {
    if (!target || !dialog || invalid) return;
    switch (dialog) {
      case 'kick':
        return run(target, { action: 'kick', reason: text || null });
      case 'ban':
        return run(target, { action: 'ban', reason: text || null, duration_minutes: minutesValue });
      case 'ban_ip':
        return run(target, { action: 'ban_ip', reason: text || null });
      case 'message':
        return run(target, { action: 'message', message: component(text) });
      case 'action_bar':
        return run(target, { action: 'action_bar', message: component(text) });
      case 'title':
        return run(target, {
          action: 'title',
          title: component(text),
          subtitle: subtitle ? component(subtitle) : null,
          ...(timing ? { fade_in: ticks(times.in), stay: ticks(times.stay), fade_out: ticks(times.out) } : {}),
        });
      case 'teleport_to_player':
        return choice && run(target, { action: 'teleport_to_player', target: choice });
      case 'send_to_server':
        return choice && run(target, { action: 'send_to_server', server: choice });
      case 'mute':
        return run(target, { action: 'mute', enabled: true, minutes: minutesValue });
      case 'kill':
        return run(target, { action: 'kill' });
    }
  };

  const who = target?.name ?? target?.uuid ?? '';
  const modal = (
    <Modal
      className='mcm-root'
      opened={dialog !== null}
      onClose={() => setDialog(null)}
      title={dialog ? t(`actions.dialog.${dialog}`, { name: who }) : ''}
    >
      <Stack>
        {(dialog === 'kick' || dialog === 'ban' || dialog === 'ban_ip') && (
          <TextInput
            label={t('actions.reason', {})}
            value={text}
            onChange={(e) => setText(e.currentTarget.value)}
            maxLength={256}
            data-autofocus
          />
        )}
        {(dialog === 'ban' || dialog === 'mute') && (
          <NumberInput
            label={t('actions.durationMinutes', {})}
            description={t('actions.durationHelp', {})}
            min={1}
            value={minutes}
            error={!minutesOk}
            onChange={setMinutes}
          />
        )}
        {(dialog === 'message' || dialog === 'action_bar') && (
          <FormattedInput label={t('actions.text', {})} value={text} onChange={setText} autoFocus />
        )}
        {dialog === 'title' && (
          <>
            <FormattedInput label={t('actions.titleText', {})} value={text} onChange={setText} autoFocus />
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
        {dialog === 'teleport_to_player' && (
          <Select
            label={t('actions.target', {})}
            searchable
            data={(players?.players ?? [])
              .filter((p) => p.online && p.uuid !== target?.uuid)
              .map((p) => ({ value: p.uuid, label: p.name ?? p.uuid }))}
            value={choice}
            onChange={setChoice}
          />
        )}
        {dialog === 'send_to_server' && (
          <Select
            label={t('actions.server', {})}
            data={(players?.server?.servers ?? []).map((s) => ({ value: s.name, label: `${s.name} (${s.players})` }))}
            value={choice}
            onChange={setChoice}
          />
        )}
        {dialog === 'kill' && <span>{t('actions.killConfirm', { name: who })}</span>}
      </Stack>
      <FormFooter>
        <Button
          color={dialog === 'ban' || dialog === 'ban_ip' || dialog === 'kill' ? 'red' : undefined}
          loading={busy}
          disabled={invalid}
          onClick={() => void submit()}
        >
          {t('common.confirm', {})}
        </Button>
        <Button variant='default' onClick={() => setDialog(null)}>
          {t('common.cancel', {})}
        </Button>
      </FormFooter>
    </Modal>
  );
  const askingName = asking?.tg.name ?? asking?.tg.uuid ?? '';
  const confirmation = (
    <ConfirmationModal
      className='mcm-root'
      opened={asking !== null}
      onClose={() => setAsking(null)}
      title={asking?.action === 'deop' ? t('actions.deopTitle', {}) : t('actions.opTitle', {})}
      confirm={asking?.action === 'deop' ? t('actions.deop', {}) : t('actions.op', {})}
      confirmColor={asking?.action === 'deop' ? undefined : 'red'}
      onConfirmed={async () => {
        if (!asking) return;
        await run(asking.tg, { action: asking.action });
        setAsking(null);
      }}
    >
      {asking?.action === 'deop'
        ? t('actions.deopConfirm', { name: askingName })
        : t('actions.opConfirm', { name: askingName })}
    </ConfirmationModal>
  );

  return {
    actions,
    run,
    open,
    busy,
    modal: (
      <>
        {modal}
        {confirmation}
      </>
    ),
  };
}

function Action({ def }: { def: ActionDef }) {
  // with a reason the button stays focusable (`data-disabled` instead of `disabled`): the reason then
  // shows on hover, on keyboard focus and when tapped on a phone
  const explained = !!def.disabled && !!def.reason;
  const button = (
    <Button
      variant='light'
      color={def.danger ? 'red' : undefined}
      leftSection={<FontAwesomeIcon icon={def.icon} />}
      disabled={def.disabled && !explained}
      data-disabled={explained || undefined}
      aria-disabled={explained || undefined}
      onClick={explained ? (e) => e.preventDefault() : def.run}
      justify='flex-start'
      style={
        explained
          ? {
              border: '1px solid var(--mantine-color-default-border)',
              color: 'var(--mantine-color-dimmed)',
              cursor: 'not-allowed',
            }
          : undefined
      }
    >
      {def.label}
    </Button>
  );
  return explained ? (
    // the panel's tooltip makes its trigger fit-content: mcm-action-tip stretches it over the grid cell again
    <Tooltip
      label={def.reason}
      className='mcm-action-tip'
      innerClassName='mcm-action-tip'
      events={{ hover: true, focus: true, touch: true }}
    >
      {button}
    </Tooltip>
  ) : (
    button
  );
}

/** The player's actions as a card of grouped buttons (`player`: talk, health, movement; `moderation`: access, restrictions, punishments). */
export default function PlayerActions({ detail, section }: { detail: PlayerDetail; section: 'player' | 'moderation' }) {
  const { t } = useExtTranslations();
  const host = usePlayerActions();
  const defs = host.actions(targetFromDetail(detail)).filter((d) => d.section === section);
  if (defs.length === 0) return null;
  const groups: ReactNode[] = GROUPS.filter((g) => g.section === section).map(({ group }) => {
    const items = defs.filter((d) => d.group === group);
    if (items.length === 0) return null;
    return (
      <Stack key={group} gap={6}>
        <Text size='xs' fw={600} c='dimmed' tt='uppercase'>
          {t(`actions.groups.${group}`, {})}
        </Text>
        <div className='mcm-action-grid'>
          {items.map((d) => (
            <Action key={d.id} def={d} />
          ))}
        </div>
      </Stack>
    );
  });
  return (
    <>
      <TitleCard
        title={section === 'player' ? t('actions.player', {}) : t('actions.moderation', {})}
        icon={<FontAwesomeIcon icon={section === 'player' ? faHandSparkles : faGavel} />}
      >
        <Stack gap='md'>{groups}</Stack>
      </TitleCard>
      {host.modal}
    </>
  );
}
