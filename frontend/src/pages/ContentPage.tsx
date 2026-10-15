import { faBoxOpen, faGear, faMagnifyingGlass, faRotate } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useSearchParams } from 'react-router';
import { httpErrorToHuman } from '@/api/axios.ts';
import sendPowerAction from '@/api/server/sendPowerAction.ts';
import Button from '@/elements/buttons/Button.tsx';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import Code from '@/elements/typography/Code.tsx';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import Browse from '../components/content/Browse.tsx';
import { KindContext } from '../components/content/common.tsx';
import InstalledList from '../components/content/InstalledList.tsx';
import { InstallerProvider, useInstaller } from '../components/content/Installer.tsx';
import { ModpackCard } from '../components/content/Modpack.tsx';
import ResourcePack from '../components/content/ResourcePack.tsx';
import SettingsModal from '../components/content/SettingsModal.tsx';
import { contentApi, qk } from '../lib/api.ts';
import { useOverview, useServerUuid } from '../lib/hooks.ts';
import { CATALOG_KINDS, type ContentKind } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

/** Plugins, mods and datapacks: browse the stores, install, update, switch off and remove. */
/** The installed modpack; its update goes through the installer (with the confirmation). */
function ModpackCardHost() {
  const installer = useInstaller();
  return <ModpackCard onInstall={(target) => void installer.install(target)} />;
}

export default function ContentPage() {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const canRestart = useServerCan('control.restart');
  const [params, setParams] = useSearchParams();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [changed, setChanged] = useState(false);
  const key = qk(server, 'content', 'target');
  const { data, isLoading, error, isFetching } = useQuery({
    queryKey: key,
    queryFn: () => contentApi.target(server),
  });

  const target = data?.target;
  const kinds = target?.kinds ?? [];
  const kindParam = params.get('kind') as ContentKind | null;
  const { data: overview } = useOverview();
  // the server resource pack is a pseudo-kind next to plugins, mods and datapacks
  const packTab = !overview?.info.is_proxy && params.get('kind') === 'resourcepack';
  const kt = kinds.find((k) => k.kind === kindParam) ?? kinds[0];
  const tab = params.get('tab') === 'installed' ? 'installed' : 'browse';
  const { data: installed } = useQuery({
    queryKey: qk(server, 'content', 'installed', kt?.kind),
    queryFn: () => contentApi.installed(server, kt!.kind, true),
    enabled: !!kt && !CATALOG_KINDS.includes(kt.kind),
  });
  // worlds and modpacks: browsing only (they are installed as a whole)
  const catalog = !!kt && CATALOG_KINDS.includes(kt.kind);
  const updates = installed?.filter((i) => i.update).length ?? 0;

  const set = (k: string, v: string | null) =>
    setParams(
      (p) => {
        if (v) p.set(k, v);
        else p.delete(k);
        return p;
      },
      { replace: true },
    );

  return (
    <ServerContentContainer
      title={t('content.title', {})}
      contentRight={
        <Group gap='xs'>
          <Button
            variant='default'
            leftSection={<FontAwesomeIcon icon={faRotate} spin={isFetching} />}
            onClick={async () => {
              client.setQueryData(key, await contentApi.target(server, true));
            }}
          >
            {t('common.refresh', {})}
          </Button>
          <Button
            variant='default'
            leftSection={<FontAwesomeIcon icon={faGear} />}
            onClick={() => setSettingsOpen(true)}
          >
            {t('content.settings', {})}
          </Button>
        </Group>
      }
    >
      {isLoading ? (
        <Spinner.Centered />
      ) : error || !target ? (
        <Alert color='red'>{error ? httpErrorToHuman(error) : ''}</Alert>
      ) : (
        <Stack>
          <Card withBorder padding='sm'>
            <Group gap='md' wrap='wrap'>
              <Group gap={6}>
                <Text size='sm' c='dimmed'>
                  {t('content.detected', {})}
                </Text>
                <Badge>{target.software ?? t('content.unknownServer', {})}</Badge>
                {target.minecraft_version && (
                  <Badge variant='light' tt='none'>
                    {target.minecraft_version}
                  </Badge>
                )}
                {(target.software_overridden || target.version_overridden) && (
                  <Text size='xs' c='dimmed'>
                    ({t('content.override', {})})
                  </Text>
                )}
              </Group>
              {kt && !catalog && (
                <Group gap={6}>
                  <Text size='sm' c='dimmed'>
                    {t('content.folder', {})}
                  </Text>
                  <Code>{`${kt.folder}/`}</Code>
                </Group>
              )}
              {kt && kt.kind !== 'datapack' && !catalog && (
                <Group gap={4}>
                  {kt.loaders.map((l) => (
                    <Badge key={l} size='sm' variant='outline' color='gray'>
                      {l}
                    </Badge>
                  ))}
                </Group>
              )}
            </Group>
          </Card>

          {changed && (
            <Alert
              color='yellow'
              title={t('content.restartTitle', {})}
              withCloseButton
              onClose={() => setChanged(false)}
            >
              <Stack gap='xs'>
                <Text size='sm'>{t('content.restartText', {})}</Text>
                {canRestart && (
                  <Button
                    className='w-fit!'
                    color='yellow'
                    leftSection={<FontAwesomeIcon icon={faRotate} />}
                    onClick={() => {
                      void sendPowerAction(server, 'restart')
                        .then(() => {
                          setChanged(false);
                          addToast(t('quick.restarting', {}), 'success');
                        })
                        .catch((e) => addToast(httpErrorToHuman(e), 'error'));
                    }}
                  >
                    {t('quick.restartNow', {})}
                  </Button>
                )}
              </Stack>
            </Alert>
          )}

          {!kt ? (
            <Alert color='gray'>{t('content.noKinds', {})}</Alert>
          ) : (
            <KindContext.Provider value={{ kind: kt.kind, target: kt }}>
              <InstallerProvider onChanged={() => setChanged(true)}>
                {(kinds.length > 1 || !overview?.info.is_proxy) && (
                  <SegmentedControl
                    className='w-fit'
                    value={packTab ? 'resourcepack' : kt.kind}
                    onChange={(v) => set('kind', v)}
                    data={[
                      ...kinds.map((k) => ({ value: k.kind, label: t(`content.kinds.${k.kind}`, {}) })),
                      ...(overview?.info.is_proxy ? [] : [{ value: 'resourcepack', label: t('content.pack.tab', {}) }]),
                    ]}
                  />
                )}
                {packTab ? (
                  <ResourcePack />
                ) : catalog ? (
                  <Stack>
                    {kt.kind === 'modpack' && <ModpackCardHost />}
                    <Browse target={target} onSettings={() => setSettingsOpen(true)} />
                  </Stack>
                ) : (
                  <Tabs
                    value={tab}
                    onChange={(v) => set('tab', v === 'installed' ? 'installed' : null)}
                    keepMounted={false}
                  >
                    <Tabs.List>
                      <Tabs.Tab value='browse' leftSection={<FontAwesomeIcon icon={faMagnifyingGlass} />}>
                        {t('content.browse', {})}
                      </Tabs.Tab>
                      <Tabs.Tab
                        value='installed'
                        leftSection={<FontAwesomeIcon icon={faBoxOpen} />}
                        rightSection={
                          installed ? (
                            <Badge size='sm' variant='light' color={updates ? 'yellow' : 'gray'}>
                              {updates ? t('content.list.updates', { count: String(updates) }) : installed.length}
                            </Badge>
                          ) : null
                        }
                      >
                        {t('content.installed', {})}
                      </Tabs.Tab>
                    </Tabs.List>
                    <Tabs.Panel value='browse' pt='md'>
                      <Browse target={target} onSettings={() => setSettingsOpen(true)} />
                    </Tabs.Panel>
                    <Tabs.Panel value='installed' pt='md'>
                      <InstalledList onChanged={() => setChanged(true)} />
                    </Tabs.Panel>
                  </Tabs>
                )}
              </InstallerProvider>
            </KindContext.Provider>
          )}
        </Stack>
      )}
      {target && data && (
        <SettingsModal
          opened={settingsOpen}
          onClose={() => setSettingsOpen(false)}
          target={target}
          software={data.software}
          onSaved={(next) => {
            client.setQueryData(key, { target: next, software: data.software });
            client.invalidateQueries({ queryKey: qk(server, 'content') });
            client.invalidateQueries({ queryKey: qk(server, 'overview') });
          }}
        />
      )}
    </ServerContentContainer>
  );
}
