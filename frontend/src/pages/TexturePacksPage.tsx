import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { httpErrorToHuman } from '@/api/axios.ts';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Card from '@/elements/data-display/Card.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Switch from '@/elements/input/Switch.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { viewFromSpec } from '../components/ItemBuilder.tsx';
import ItemIcon from '../components/ItemIcon.tsx';
import McText from '../components/McText.tsx';
import PackList, { formatMb, PackIcon } from '../components/PackList.tsx';
import { packsApi, qk, userPacks } from '../lib/api.ts';
import { useServerUuid } from '../lib/hooks.ts';
import type { TexturePackPreferences } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

const PREVIEW = [
  'minecraft:diamond_sword',
  'minecraft:grass_block',
  'minecraft:oak_log',
  'minecraft:chest',
  'minecraft:golden_apple',
  'minecraft:bow',
  'minecraft:shield',
  'minecraft:enchanting_table',
  'minecraft:diamond_chestplate',
];

function Preview() {
  const { t } = useExtTranslations();
  return (
    <Card withBorder className='mcm-pack-preview'>
      <Group gap='xs'>
        {PREVIEW.map((id) => (
          <span key={id} className='mcm-slot'>
            <ItemIcon item={viewFromSpec({ id, count: 1 })} size={32} />
          </span>
        ))}
      </Group>
      <McText component={t('packs.previewText', {})} scale={2} />
    </Card>
  );
}

export default function TexturePacksPage() {
  const { t } = useExtTranslations();
  const { addToast } = useToast();
  const server = useServerUuid();
  const client = useQueryClient();
  const key = qk(server, 'texture-packs');
  const { data, isLoading, error } = useQuery({ queryKey: key, queryFn: () => packsApi.list(server) });
  const refresh = () => client.invalidateQueries({ queryKey: key });

  const savePrefs = (prefs: TexturePackPreferences) =>
    packsApi
      .preferences(server, prefs)
      .then(refresh)
      .catch((e) => addToast(httpErrorToHuman(e), 'error'));

  if (isLoading) return <Spinner.Centered />;

  return (
    <ServerContentContainer title={t('packs.pageTitle', {})}>
      <Stack>
        {error || !data ? (
          <Alert color='red'>{error ? httpErrorToHuman(error) : t('packs.failed', {})}</Alert>
        ) : (
          <>
            <Text size='sm' c='dimmed'>
              {t('packs.intro', {})}
            </Text>
            <Preview />

            <TitleCard title={t('packs.yours', {})}>
              <PackList
                endpoints={userPacks(server)}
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
                            <PackIcon endpoints={userPacks(server)} pack={pack} />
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
    </ServerContentContainer>
  );
}
