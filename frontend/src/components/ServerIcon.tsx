import { faFloppyDisk, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, assetUrl, qk } from '../lib/api.ts';
import { useServerUuid } from '../lib/hooks.ts';
import { useExtTranslations } from '../translations.ts';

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

/** Whether the server has an icon (`server-icon.png`), from the world state. */
export function useServerIcon() {
  const server = useServerUuid();
  const { data } = useQuery({ queryKey: qk(server, 'world'), queryFn: () => api.world(server) });
  return !!data?.icon;
}

/** The server icon with upload and remove; `version` changes after each change (for previews). */
export default function ServerIcon({ version, onChanged }: { version: number; onChanged: () => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const hasIcon = useServerIcon();
  const [busy, setBusy] = useState<'icon' | 'icon-remove' | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const changed = async (message: string, restart: boolean) => {
    addToast(`${message}${restart ? ` ${t('quick.world.iconRestart', {})}` : ''}`, 'success');
    onChanged();
    await client.invalidateQueries({ queryKey: qk(server, 'world') });
  };
  return (
    <Stack gap={6}>
      <Text size='sm' fw={500}>
        {t('quick.world.icon', {})}
      </Text>
      <Group gap='md' wrap='nowrap'>
        <span className='mcm-server-icon'>
          {hasIcon ? (
            <img src={api.iconUrl(server, version)} alt='' width={64} height={64} />
          ) : (
            // the game's own icon for servers without one, like the MOTD preview and the server list show
            <Tooltip label={t('quick.world.iconDefault', {})}>
              <img
                src={assetUrl(server, 'assets/minecraft/textures/misc/unknown_server.png')}
                alt=''
                width={64}
                height={64}
                className='opacity-60'
              />
            </Tooltip>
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
            {hasIcon && (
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
                    await changed(t('quick.world.iconRemoved', {}), r.restart);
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
            await changed(t('quick.world.iconSaved', {}), r.restart);
          } catch (err) {
            addToast(httpErrorToHuman(err), 'error');
          } finally {
            setBusy(null);
          }
        }}
      />
    </Stack>
  );
}
