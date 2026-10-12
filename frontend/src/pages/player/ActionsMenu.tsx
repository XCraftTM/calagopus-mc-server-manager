import {
  faBan,
  faBolt,
  faBowlFood,
  faChevronDown,
  faCommentDots,
  faCrown,
  faDoorOpen,
  faFlask,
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
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useState } from 'react';
import Button from '@/elements/buttons/Button.tsx';
import NumberInput from '@/elements/input/NumberInput.tsx';
import Select from '@/elements/input/Select.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { Modal, ModalFooter } from '@/elements/modals/Modal.tsx';
import Menu from '@/elements/overlays/Menu.tsx';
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

export default function ActionsMenu({ detail }: { detail: PlayerDetail }) {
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

  return (
    <>
      <Menu position='bottom-end' width={240} shadow='md'>
        <Menu.Target>
          <Button rightSection={<FontAwesomeIcon icon={faChevronDown} />}>{t('actions.title', {})}</Button>
        </Menu.Target>
        <Menu.Dropdown>
          {can.edit && (
            <>
              <Menu.Label>{t('actions.player', {})}</Menu.Label>
              <Menu.Item
                leftSection={<FontAwesomeIcon icon={faCommentDots} />}
                disabled={!online}
                onClick={() => open('message')}
              >
                {t('actions.message', {})}
              </Menu.Item>
              <Menu.Item
                leftSection={<FontAwesomeIcon icon={faHeading} />}
                disabled={!online}
                onClick={() => open('title')}
              >
                {t('actions.showTitle', {})}
              </Menu.Item>
              {!proxy && (
                <>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faHeartPulse} />}
                    disabled={!online}
                    onClick={() => run({ action: 'heal' })}
                  >
                    {t('actions.heal', {})}
                  </Menu.Item>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faBowlFood} />}
                    disabled={!online}
                    onClick={() => run({ action: 'feed' })}
                  >
                    {t('actions.feed', {})}
                  </Menu.Item>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faFlask} />}
                    disabled={!online}
                    onClick={() => run({ action: 'clear_effects' })}
                  >
                    {t('actions.clearEffects', {})}
                  </Menu.Item>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faLocationArrow} />}
                    disabled={!online}
                    onClick={() => open('teleport_to_player')}
                  >
                    {t('actions.teleportToPlayer', {})}
                  </Menu.Item>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faHouse} />}
                    disabled={!online || !plugin}
                    onClick={() => run({ action: 'teleport_to_spawn' })}
                  >
                    {t('actions.teleportToSpawn', {})}
                  </Menu.Item>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faBolt} />}
                    disabled={!online}
                    onClick={() => run({ action: 'strike' })}
                  >
                    {t('actions.strike', {})}
                  </Menu.Item>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faSkull} />}
                    color='red'
                    disabled={!online}
                    onClick={() => open('kill')}
                  >
                    {t('actions.kill', {})}
                  </Menu.Item>
                </>
              )}
              {proxy && (
                <Menu.Item
                  leftSection={<FontAwesomeIcon icon={faNetworkWired} />}
                  disabled={!online}
                  onClick={() => open('send_to_server')}
                >
                  {t('actions.sendToServer', {})}
                </Menu.Item>
              )}
            </>
          )}
          {can.moderate && (
            <>
              <Menu.Divider />
              <Menu.Label>{t('actions.moderation', {})}</Menu.Label>
              <Menu.Item
                leftSection={<FontAwesomeIcon icon={faDoorOpen} />}
                disabled={!online}
                onClick={() => open('kick')}
              >
                {t('actions.kick', {})}
              </Menu.Item>
              {!proxy &&
                (detail.summary.banned ? (
                  <Menu.Item leftSection={<FontAwesomeIcon icon={faUnlock} />} onClick={() => run({ action: 'unban' })}>
                    {t('actions.unban', {})}
                  </Menu.Item>
                ) : (
                  <Menu.Item leftSection={<FontAwesomeIcon icon={faBan} />} color='red' onClick={() => open('ban')}>
                    {t('actions.ban', {})}
                  </Menu.Item>
                ))}
              {!proxy && (
                <Menu.Item
                  leftSection={<FontAwesomeIcon icon={faBan} />}
                  color='red'
                  disabled={!online}
                  onClick={() => open('ban_ip')}
                >
                  {t('actions.banIp', {})}
                </Menu.Item>
              )}
              {plugin && !proxy && (
                <>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faSnowflake} />}
                    onClick={() => run({ action: 'freeze', enabled: !live.frozen })}
                  >
                    {live.frozen ? t('actions.unfreeze', {}) : t('actions.freeze', {})}
                  </Menu.Item>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faVolumeXmark} />}
                    onClick={() => (live.muted ? run({ action: 'mute', enabled: false }) : open('mute'))}
                  >
                    {live.muted ? t('actions.unmute', {}) : t('actions.mute', {})}
                  </Menu.Item>
                </>
              )}
              {!proxy && (
                <>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faCrown} />}
                    onClick={() => run({ action: detail.summary.op_level !== null ? 'deop' : 'op' })}
                  >
                    {detail.summary.op_level !== null ? t('actions.deop', {}) : t('actions.op', {})}
                  </Menu.Item>
                  <Menu.Item
                    leftSection={<FontAwesomeIcon icon={faListCheck} />}
                    onClick={() => run({ action: detail.summary.whitelisted ? 'whitelist_remove' : 'whitelist_add' })}
                  >
                    {detail.summary.whitelisted ? t('actions.whitelistRemove', {}) : t('actions.whitelistAdd', {})}
                  </Menu.Item>
                </>
              )}
            </>
          )}
        </Menu.Dropdown>
      </Menu>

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
