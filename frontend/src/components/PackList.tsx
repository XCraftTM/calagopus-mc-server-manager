import { faArrowDown, faArrowUp, faImage, faTrash, faUpload } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Progress, Text } from '@mantine/core';
import { useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Switch from '@/elements/input/Switch.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { type PackEndpoints, packsApi } from '../lib/api.ts';
import type { TexturePack } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

export const formatMb = (bytes: number) => `${(bytes / 1024 / 1024).toFixed(1)} MiB`;

export function PackIcon({ endpoints, pack }: { endpoints: PackEndpoints; pack: TexturePack }) {
  return (
    <span className='mcm-pack-icon'>
      {pack.has_icon ? (
        <img src={packsApi.iconUrl(endpoints, pack.uuid)} alt='' draggable={false} />
      ) : (
        <FontAwesomeIcon icon={faImage} />
      )}
    </span>
  );
}

/** Ordered pack list (top wins) with upload, enable, reorder and delete. */
export default function PackList({
  endpoints,
  packs,
  canUpload,
  uploadDisabledReason,
  maxMb,
  onChanged,
}: {
  endpoints: PackEndpoints;
  packs: TexturePack[];
  canUpload: boolean;
  uploadDisabledReason?: string | null;
  maxMb: number;
  onChanged: () => void;
}) {
  const { t } = useExtTranslations();
  const { addToast } = useToast();
  const input = useRef<HTMLInputElement>(null);
  const [progress, setProgress] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [remove, setRemove] = useState<TexturePack | null>(null);

  const run = async (f: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await f();
      onChanged();
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(false);
    }
  };

  const upload = async (file: File) => {
    if (file.size > maxMb * 1024 * 1024) {
      addToast(t('packs.tooLarge', { max: `${maxMb} MiB` }), 'error');
      return;
    }
    setProgress(0);
    try {
      const pack = await packsApi.upload(endpoints, file, setProgress);
      addToast(t('packs.uploaded', { name: pack.name }), 'success');
      onChanged();
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setProgress(null);
    }
  };

  const move = (index: number, by: number) => {
    const order = packs.map((p) => p.uuid);
    const [item] = order.splice(index, 1);
    order.splice(index + by, 0, item);
    void run(() => packsApi.order(endpoints, order));
  };

  return (
    <Stack gap='sm'>
      <Group>
        <input
          ref={input}
          type='file'
          accept='.zip,application/zip'
          hidden
          onChange={(e) => {
            const file = e.currentTarget.files?.[0];
            e.currentTarget.value = '';
            if (file) void upload(file);
          }}
        />
        <Button
          leftSection={<FontAwesomeIcon icon={faUpload} />}
          disabled={!canUpload || progress !== null}
          loading={progress !== null}
          onClick={() => input.current?.click()}
        >
          {t('packs.upload', {})}
        </Button>
        <Text size='xs' c='dimmed'>
          {uploadDisabledReason ?? t('packs.uploadHelp', { max: `${maxMb} MiB` })}
        </Text>
      </Group>
      {progress !== null && <Progress value={progress * 100} animated />}

      {packs.length === 0 ? (
        <Text size='sm' c='dimmed'>
          {t('packs.none', {})}
        </Text>
      ) : (
        packs.map((pack, i) => (
          <Card key={pack.uuid} withBorder padding='sm'>
            <Group wrap='nowrap' justify='space-between'>
              <Group wrap='nowrap' gap='sm' className='min-w-0'>
                <PackIcon endpoints={endpoints} pack={pack} />
                <div className='min-w-0'>
                  <Text fw={600} truncate>
                    {pack.name}
                  </Text>
                  {pack.description && (
                    <Text size='xs' c='dimmed' lineClamp={2}>
                      {pack.description}
                    </Text>
                  )}
                  <Text size='xs' c='dimmed'>
                    {formatMb(pack.size)}
                  </Text>
                </div>
              </Group>
              <Group wrap='nowrap' gap={4}>
                <Switch
                  aria-label={t('packs.enabled', {})}
                  checked={pack.enabled}
                  disabled={busy}
                  onChange={(e) => {
                    const enabled = e.currentTarget.checked;
                    void run(() => packsApi.update(endpoints, pack.uuid, { enabled }));
                  }}
                />
                <ActionIcon
                  variant='subtle'
                  aria-label={t('packs.moveUp', {})}
                  disabled={busy || i === 0}
                  onClick={() => move(i, -1)}
                >
                  <FontAwesomeIcon icon={faArrowUp} />
                </ActionIcon>
                <ActionIcon
                  variant='subtle'
                  aria-label={t('packs.moveDown', {})}
                  disabled={busy || i === packs.length - 1}
                  onClick={() => move(i, 1)}
                >
                  <FontAwesomeIcon icon={faArrowDown} />
                </ActionIcon>
                <ActionIcon
                  variant='subtle'
                  color='red'
                  aria-label={t('common.remove', {})}
                  disabled={busy}
                  onClick={() => setRemove(pack)}
                >
                  <FontAwesomeIcon icon={faTrash} />
                </ActionIcon>
              </Group>
            </Group>
          </Card>
        ))
      )}

      <ConfirmationModal
        opened={!!remove}
        onClose={() => setRemove(null)}
        title={t('packs.removeTitle', {})}
        confirm={t('common.remove', {})}
        onConfirmed={async () => {
          const pack = remove;
          setRemove(null);
          if (pack) await run(() => packsApi.remove(endpoints, pack.uuid));
        }}
      >
        {remove ? t('packs.removeText', { name: remove.name }) : ''}
      </ConfirmationModal>
    </Stack>
  );
}
