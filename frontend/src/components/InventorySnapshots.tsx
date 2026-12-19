import { faClockRotateLeft, faRotateLeft } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import EmptyState from '@/elements/feedback/EmptyState.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, qk } from '../lib/api.ts';
import { relativeTime, useServerUuid } from '../lib/hooks.ts';
import { formatDateTime, parseUtcMs } from '../lib/locale.ts';
import type { Equipment, InventorySnapshot, ItemView } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import { ContainerGrid, PlayerInventory } from './InventoryGrid.tsx';

/** The snapshot's items laid out like a player: inventory, equipment, ender chest. */
function layout(items: { slot: string; item: ItemView }[]) {
  const inventory: ItemView[] = [];
  const ender: ItemView[] = [];
  const equipment: Equipment = { head: null, chest: null, legs: null, feet: null, offhand: null, body: null };
  for (const { slot, item } of items) {
    const [kind, idx] = slot.split(':');
    if (kind === 'inv') inventory.push({ ...item, slot: Number(idx) });
    else if (kind === 'ender') ender.push({ ...item, slot: Number(idx) });
    else if (kind === 'armor' && (idx === 'head' || idx === 'chest' || idx === 'legs' || idx === 'feet'))
      equipment[idx] = item;
    else if (kind === 'offhand') equipment.offhand = item;
  }
  return { inventory, ender, equipment };
}

function Preview({ uuid, snapshot, offhand }: { uuid: string; snapshot: InventorySnapshot; offhand: boolean }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'snapshot', uuid, snapshot.uuid),
    queryFn: () => api.snapshot(server, uuid, snapshot.uuid),
    staleTime: Infinity,
  });
  const view = useMemo(() => (data ? layout(data.items) : null), [data]);
  if (isLoading) return <Spinner.Centered />;
  if (error || !view) return <Alert color='red'>{httpErrorToHuman(error)}</Alert>;
  return (
    <div className='mcm-snapshot-preview'>
      <Card withBorder className='mcm-inventory-card'>
        <PlayerInventory
          inventory={view.inventory}
          equipment={view.equipment}
          offhand={offhand}
          selected={-1}
          editable={false}
        />
      </Card>
      <Text size='xs' fw={600} c='dimmed' mt='sm' mb={4}>
        {t('inventory.enderChest', {})}
      </Text>
      <Card withBorder className='mcm-inventory-card'>
        <ContainerGrid group='snapshot' prefix='ender:' items={view.ender} editable={false} />
      </Card>
    </div>
  );
}

/**
 * The Snapshots button of the inventory tab: copies taken before every change from the panel,
 * to look at (items can be copied out with a right-click) and put back.
 */
export default function InventorySnapshots({
  uuid,
  name,
  editable,
  offhand,
}: {
  uuid: string;
  name: string | null | undefined;
  editable: boolean;
  offhand: boolean;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const [opened, setOpened] = useState(false);
  const [selected, setSelected] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);

  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'snapshots', uuid),
    queryFn: () => api.snapshots(server, uuid),
    enabled: opened,
  });
  const list = data?.snapshots ?? [];
  const current = list.find((s) => s.uuid === selected) ?? list[0] ?? null;

  const restore = async () => {
    if (!current) return;
    try {
      const r = await api.restoreSnapshot(server, uuid, name, current.uuid);
      addToast(
        r.changed === 0 ? t('snapshots.unchanged', {}) : t('snapshots.restored', { count: String(r.changed) }),
        r.changed === 0 ? 'info' : 'success',
      );
      setSelected(null);
      await Promise.all([
        client.invalidateQueries({ queryKey: qk(server, 'player', uuid) }),
        client.invalidateQueries({ queryKey: qk(server, 'snapshots', uuid) }),
      ]);
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    }
  };

  return (
    <>
      <Button
        variant='default'
        leftSection={<FontAwesomeIcon icon={faClockRotateLeft} />}
        onClick={() => setOpened(true)}
      >
        {t('snapshots.button', {})}
      </Button>
      <Modal
        className='mcm-root'
        opened={opened}
        onClose={() => setOpened(false)}
        title={t('snapshots.title', {})}
        size='xl'
      >
        <Text size='sm' c='dimmed' mb='md'>
          {t('snapshots.help', { keep: String(data?.keep ?? 50) })}
        </Text>
        {isLoading ? (
          <Spinner.Centered />
        ) : error ? (
          <Alert color='red'>{httpErrorToHuman(error)}</Alert>
        ) : list.length === 0 ? (
          <EmptyState
            icon={faClockRotateLeft}
            title={t('snapshots.emptyTitle', {})}
            description={t('snapshots.empty', {})}
          />
        ) : (
          <div className='mcm-snapshots'>
            <ul className='mcm-snapshot-list' aria-label={t('snapshots.title', {})}>
              {list.map((s) => {
                const ms = parseUtcMs(s.created);
                const active = s.uuid === current?.uuid;
                return (
                  <li key={s.uuid}>
                    <button
                      type='button'
                      className='mcm-snapshot-item'
                      aria-current={active ? 'true' : undefined}
                      onClick={() => setSelected(s.uuid)}
                    >
                      <span className='mcm-snapshot-when'>
                        <time
                          dateTime={Number.isFinite(ms) ? new Date(ms).toISOString() : undefined}
                          title={formatDateTime(ms)}
                        >
                          {relativeTime(ms)}
                        </time>
                        <Badge
                          size='xs'
                          variant='light'
                          color={s.reason === 'kill' ? 'red' : s.reason === 'restore' ? 'blue' : 'gray'}
                        >
                          {t(
                            `snapshots.reasons.${s.reason === 'kill' || s.reason === 'restore' ? s.reason : 'inventory'}`,
                            {},
                          )}
                        </Badge>
                      </span>
                      <span className='mcm-snapshot-meta'>
                        {t('snapshots.meta', { user: s.user_name, count: String(s.count) })}
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
            {current && (
              <div className='mcm-snapshot-detail'>
                {current.source === 'saved' && current.reason !== 'kill' && (
                  <Text size='xs' c='dimmed' mb='xs'>
                    {t('snapshots.fromFile', {})}
                  </Text>
                )}
                <Preview key={current.uuid} uuid={uuid} snapshot={current} offhand={offhand} />
                <div className='mcm-snapshot-actions'>
                  <Text size='xs' c='dimmed'>
                    {t('snapshots.copyHint', {})}
                  </Text>
                  <Button
                    leftSection={<FontAwesomeIcon icon={faRotateLeft} />}
                    disabled={!editable}
                    onClick={() => setConfirm(true)}
                  >
                    {t('snapshots.restore', {})}
                  </Button>
                </div>
              </div>
            )}
          </div>
        )}
      </Modal>
      <ConfirmationModal
        opened={confirm}
        onClose={() => setConfirm(false)}
        title={t('snapshots.confirmTitle', {})}
        confirm={t('snapshots.restore', {})}
        onConfirmed={async () => {
          await restore();
          setConfirm(false);
        }}
      >
        {t('snapshots.confirm', { when: current ? formatDateTime(parseUtcMs(current.created)) : '' })}
      </ConfirmationModal>
    </>
  );
}
