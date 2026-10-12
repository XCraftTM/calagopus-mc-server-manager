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
  type IconDefinition,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { type ReactNode, useState } from 'react';
import Button from '@/elements/buttons/Button.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import NumberInput from '@/elements/input/NumberInput.tsx';
import Select from '@/elements/input/Select.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { Modal, ModalFooter } from '@/elements/modals/Modal.tsx';
import { useCan, usePlayerMutations, usePlayers } from '../../lib/hooks.ts';
import { NAMED_COLORS } from '../../lib/text.ts';
import type { PlayerAction, PlayerDetail } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

type Dialog =
  | 'kick'
  | 'ban'
  | 'ban_ip'
  | 'message'
  | 'title'
  | 'teleport_to_player'
  | 'mute'
  | 'send_to_server'
  | 'kill'
  | null;

function Action({
  icon,
  danger,
  disabled,
  onClick,
  children,
}: {
  icon: IconDefinition;
  danger?: boolean;
  disabled?: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Button
      variant='light'
      color={danger ? 'red' : undefined}
      leftSection={<FontAwesomeIcon icon={icon} />}
      disabled={disabled}
      onClick={onClick}
      justify='flex-start'
    >
      {children}
    </Button>
  );
}

/** The player's actions as a card of buttons (`player`: messages, heal, teleport, …; `moderation`: kick, ban, …). */
export default function PlayerActions({ detail, section }: { detail: PlayerDetail; section: 'player' | 'moderation' }) {
  const { t } = useExtTranslations();
  const can = useCan();
  const uuid = detail.summary.uuid;
  const name = detail.summary.name;
  const m = usePlayerMutations(uuid, name);
  const { data: players } = usePlayers();
  const [dialog, setDialog] = useState<Dialog>(null);
  const [text, setText] = useState('');
  const [color, setColor] = useState<string | null>('yellow');
  const [minutes, setMinutes] = useState<number | ''>('');
  const [target, setTarget] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const online = detail.online_state === 'online';
  const live = detail.live ?? {};
  const proxy = !!live.proxy;
  const plugin = detail.plugin;

  const run = async (action: PlayerAction) => {
    setBusy(true);
    try {
      await m.action(action);
      setDialog(null);
      setText('');
      setMinutes('');
    } catch {
      // toast already shown
    } finally {
      setBusy(false);
    }
  };

  const open = (d: Dialog) => {
    setText('');
    setMinutes('');
    setTarget(null);
    setDialog(d);
  };

  const component = () => ({ text, ...(color ? { color } : {}) });

  if (section === 'player' ? !can.edit : !can.moderate) return null;

  return (
    <>
      <TitleCard
        title={section === 'player' ? t('actions.player', {}) : t('actions.moderation', {})}
        icon={<FontAwesomeIcon icon={section === 'player' ? faHandSparkles : faGavel} />}
      >
        <div className='mcm-action-grid'>
          {section === 'player' && can.edit && (
            <>
              <Action icon={faCommentDots} disabled={!online} onClick={() => open('message')}>
                {t('actions.message', {})}
              </Action>
              <Action icon={faHeading} disabled={!online} onClick={() => open('title')}>
                {t('actions.showTitle', {})}
              </Action>
              {!proxy && (
                <>
                  <Action icon={faHeartPulse} disabled={!online} onClick={() => run({ action: 'heal' })}>
                    {t('actions.heal', {})}
                  </Action>
                  <Action icon={faBowlFood} disabled={!online} onClick={() => run({ action: 'feed' })}>
                    {t('actions.feed', {})}
                  </Action>
                  <Action icon={faFlask} disabled={!online} onClick={() => run({ action: 'clear_effects' })}>
                    {t('actions.clearEffects', {})}
                  </Action>
                  <Action icon={faLocationArrow} disabled={!online} onClick={() => open('teleport_to_player')}>
                    {t('actions.teleportToPlayer', {})}
                  </Action>
                  <Action
                    icon={faHouse}
                    disabled={!online || !plugin}
                    onClick={() => run({ action: 'teleport_to_spawn' })}
                  >
                    {t('actions.teleportToSpawn', {})}
                  </Action>
                  <Action icon={faBolt} disabled={!online} onClick={() => run({ action: 'strike' })}>
                    {t('actions.strike', {})}
                  </Action>
                  <Action icon={faSkull} danger disabled={!online} onClick={() => open('kill')}>
                    {t('actions.kill', {})}
                  </Action>
                </>
              )}
              {proxy && (
                <Action icon={faNetworkWired} disabled={!online} onClick={() => open('send_to_server')}>
                  {t('actions.sendToServer', {})}
                </Action>
              )}
            </>
          )}
          {section === 'moderation' && can.moderate && (
            <>
              <Action icon={faDoorOpen} disabled={!online} onClick={() => open('kick')}>
                {t('actions.kick', {})}
              </Action>
              {!proxy &&
                (detail.summary.banned ? (
                  <Action icon={faUnlock} onClick={() => run({ action: 'unban' })}>
                    {t('actions.unban', {})}
                  </Action>
                ) : (
                  <Action icon={faBan} danger onClick={() => open('ban')}>
                    {t('actions.ban', {})}
                  </Action>
                ))}
              {!proxy && (
                <Action icon={faBan} danger disabled={!online} onClick={() => open('ban_ip')}>
                  {t('actions.banIp', {})}
                </Action>
              )}
              {plugin && !proxy && (
                <>
                  <Action icon={faSnowflake} onClick={() => run({ action: 'freeze', enabled: !live.frozen })}>
                    {live.frozen ? t('actions.unfreeze', {}) : t('actions.freeze', {})}
                  </Action>
                  <Action
                    icon={faVolumeXmark}
                    onClick={() => (live.muted ? run({ action: 'mute', enabled: false }) : open('mute'))}
                  >
                    {live.muted ? t('actions.unmute', {}) : t('actions.mute', {})}
                  </Action>
                </>
              )}
              {!proxy && (
                <>
                  <Action
                    icon={faCrown}
                    onClick={() => run({ action: detail.summary.op_level !== null ? 'deop' : 'op' })}
                  >
                    {detail.summary.op_level !== null ? t('actions.deop', {}) : t('actions.op', {})}
                  </Action>
                  <Action
                    icon={faListCheck}
                    onClick={() => run({ action: detail.summary.whitelisted ? 'whitelist_remove' : 'whitelist_add' })}
                  >
                    {detail.summary.whitelisted ? t('actions.whitelistRemove', {}) : t('actions.whitelistAdd', {})}
                  </Action>
                </>
              )}
            </>
          )}
        </div>
      </TitleCard>

      <Modal
        opened={dialog !== null}
        onClose={() => setDialog(null)}
        title={dialog ? t(`actions.dialog.${dialog}`, { name: name ?? uuid }) : ''}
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
              onChange={(v) => setMinutes(v === '' ? '' : Number(v))}
            />
          )}
          {(dialog === 'message' || dialog === 'title') && (
            <>
              <TextInput
                label={t('actions.text', {})}
                value={text}
                onChange={(e) => setText(e.currentTarget.value)}
                maxLength={1000}
                data-autofocus
              />
              <Select
                label={t('builder.color', {})}
                data={Object.keys(NAMED_COLORS).map((c) => ({ value: c, label: c.replace(/_/g, ' ') }))}
                value={color}
                onChange={setColor}
                clearable
              />
            </>
          )}
          {dialog === 'teleport_to_player' && (
            <Select
              label={t('actions.target', {})}
              searchable
              data={(players?.players ?? [])
                .filter((p) => p.online && p.uuid !== uuid)
                .map((p) => ({ value: p.uuid, label: p.name ?? p.uuid }))}
              value={target}
              onChange={setTarget}
            />
          )}
          {dialog === 'send_to_server' && (
            <Select
              label={t('actions.server', {})}
              data={(players?.server?.servers ?? []).map((s) => ({ value: s.name, label: `${s.name} (${s.players})` }))}
              value={target}
              onChange={setTarget}
            />
          )}
          {dialog === 'kill' && <span>{t('actions.killConfirm', { name: name ?? uuid })}</span>}
        </Stack>
        <ModalFooter>
          <Button variant='default' onClick={() => setDialog(null)}>
            {t('common.cancel', {})}
          </Button>
          <Button
            color={dialog === 'ban' || dialog === 'ban_ip' || dialog === 'kill' ? 'red' : undefined}
            loading={busy}
            disabled={
              ((dialog === 'message' || dialog === 'title') && !text) ||
              ((dialog === 'teleport_to_player' || dialog === 'send_to_server') && !target)
            }
            onClick={() => {
              const submit = () => {
                switch (dialog) {
                  case 'kick':
                    return run({ action: 'kick', reason: text || null });
                  case 'ban':
                    return run({
                      action: 'ban',
                      reason: text || null,
                      duration_minutes: minutes === '' ? null : minutes,
                    });
                  case 'ban_ip':
                    return run({ action: 'ban_ip', reason: text || null });
                  case 'message':
                    return run({ action: 'message', message: component() });
                  case 'title':
                    return run({ action: 'title', title: component() });
                  case 'teleport_to_player':
                    return target && run({ action: 'teleport_to_player', target });
                  case 'send_to_server':
                    return target && run({ action: 'send_to_server', server: target });
                  case 'mute':
                    return run({ action: 'mute', enabled: true, minutes: minutes === '' ? null : minutes });
                  case 'kill':
                    return run({ action: 'kill' });
                }
              };
              void submit();
            }}
          >
            {t('common.confirm', {})}
          </Button>
        </ModalFooter>
      </Modal>
    </>
  );
}
