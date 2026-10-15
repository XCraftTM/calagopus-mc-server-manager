import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { httpErrorToHuman } from '@/api/axios.ts';
import AccountContentContainer from '@/elements/containers/AccountContentContainer.tsx';
import Card from '@/elements/data-display/Card.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Switch from '@/elements/input/Switch.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import PackList, { formatMb, PackIcon } from '../components/PackList.tsx';
import { packsApi, qk, userPacks } from '../lib/api.ts';
import type { TexturePackPreferences } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

const PREVIEW = [
  'item/diamond_sword',
  'block/grass_block_side',
  'block/oak_log',
  'item/golden_apple',
  'item/bow',
  'block/crafting_table_front',
  'item/diamond_chestplate',
  'block/stone_bricks',
  'item/ender_pearl',
];

/** Textures as the user sees them now (a plain view; the server pages show the 3D models). */
function Preview({ version }: { version: string }) {
  return (
    <Card withBorder className='mcm-pack-preview'>
      <Group gap='xs'>
        {PREVIEW.map((p) => (
          <span key={p} className='mcm-slot'>
            <img
              className='mcm-pack-preview-img'
              src={packsApi.previewUrl(`assets/minecraft/textures/${p}.png`, version)}
              alt=''
              draggable={false}
            />
          </span>
        ))}
      </Group>
    </Card>
  );
}

export default function TexturePacksPage() {
  const { t } = useExtTranslations();
  const { addToast } = useToast();
  const client = useQueryClient();
  const key = qk('texture-packs');
  const { data, isLoading, error } = useQuery({ queryKey: key, queryFn: () => packsApi.list() });
  const refresh = () => client.invalidateQueries({ queryKey: key });

  const savePrefs = (prefs: TexturePackPreferences) =>
    packsApi
      .preferences(prefs)
      .then(refresh)
      .catch((e) => addToast(httpErrorToHuman(e), 'error'));

  if (isLoading) return <Spinner.Centered />;

  return (
    <AccountContentContainer title={t('packs.pageTitle', {})}>
      <Stack className='mcm-root'>
        {error || !data ? (
          <Alert color='red'>{error ? httpErrorToHuman(error) : t('packs.failed', {})}</Alert>
        ) : (
          <>
            <Text size='sm' c='dimmed'>
              {t('packs.intro', {})}
            </Text>
            <Preview version={data.version} />

            <TitleCard title={t('packs.yours', {})}>
              <PackList
                endpoints={userPacks}
                packs={data.packs}
                maxMb={data.limits.max_mb}
                canUpload={data.limits.uploads_allowed && data.packs.length < data.limits.max_packs}
                uploadDisabledReason={
                  !data.limits.uploads_allowed
                    ? t('packs.uploadsDisabled', {})
                    : data.packs.length >= data.limits.max_packs
                      ? t('packs.limitReached', { max: data.limits.max_packs })
                      : null
                }
                onChanged={refresh}
              />
            </TitleCard>

            {data.defaults.length > 0 && (
              <TitleCard title={t('packs.defaults', {})}>
                <Stack gap='sm'>
                  <Switch
                    label={t('packs.useDefaults', {})}
                    description={t('packs.useDefaultsHelp', {})}
                    checked={data.preferences.use_defaults}
                    onChange={(e) => savePrefs({ ...data.preferences, use_defaults: e.currentTarget.checked })}
                  />
                  {data.defaults.map((pack) => {
                    const off = data.preferences.disabled_defaults.includes(pack.uuid);
                    return (
                      <Card key={pack.uuid} withBorder padding='sm'>
                        <Group wrap='nowrap' justify='space-between'>
                          <Group wrap='nowrap' gap='sm' className='min-w-0'>
                            <PackIcon endpoints={userPacks} pack={pack} />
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
                                {pack.enabled ? formatMb(pack.size) : t('packs.disabledByAdmin', {})}
                              </Text>
                            </div>
                          </Group>
                          <Switch
                            aria-label={t('packs.enabled', {})}
                            checked={pack.enabled && data.preferences.use_defaults && !off}
                            disabled={!pack.enabled || !data.preferences.use_defaults}
                            onChange={(e) => {
                              const disabled = data.preferences.disabled_defaults.filter((u) => u !== pack.uuid);
                              if (!e.currentTarget.checked) disabled.push(pack.uuid);
                              savePrefs({ ...data.preferences, disabled_defaults: disabled });
                            }}
                          />
                        </Group>
                      </Card>
                    );
                  })}
                </Stack>
              </TitleCard>
            )}
          </>
        )}
      </Stack>
    </AccountContentContainer>
  );
}
