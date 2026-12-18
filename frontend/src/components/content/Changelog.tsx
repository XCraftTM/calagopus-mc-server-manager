import { faFileLines } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import Markdown from 'react-markdown';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { contentApi, qk } from '../../lib/api.ts';
import { useServerUuid } from '../../lib/hooks.ts';
import { formatDate } from '../../lib/locale.ts';
import type { ContentKind, ContentStore } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

export interface ChangelogTarget {
  kind: ContentKind;
  store: ContentStore;
  project: string;
  /** installed version id */
  from?: string | null;
  /** new version id */
  to?: string | null;
  title: string;
}

function ChangelogBody({ target }: { target: ChangelogTarget }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'changelog', target.store, target.project, target.from, target.to),
    queryFn: () => contentApi.changelog(server, target),
    staleTime: 600_000,
  });
  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{httpErrorToHuman(error)}</Alert>;
  if (data.length === 0)
    return (
      <Text size='sm' c='dimmed'>
        {t('content.changelog.none', {})}
      </Text>
    );
  return (
    <Stack>
      {data.map((v) => (
        <Card key={v.id} withBorder>
          <Text fw={600}>{v.name}</Text>
          <Text size='xs' c='dimmed' mb='xs'>
            {v.date ? formatDate(v.date) : ''}
          </Text>
          {v.changelog ? (
            <div className='mcm-changelog'>
              {/* no raw HTML: react-markdown escapes it */}
              <Markdown>{v.changelog}</Markdown>
            </div>
          ) : (
            <Text size='sm' c='dimmed'>
              {t('content.changelog.empty', {})}
            </Text>
          )}
        </Card>
      ))}
    </Stack>
  );
}

/** "Changelog" button: what changed between the installed and the new version. */
export function ChangelogButton({ target, size = 'xs' }: { target: ChangelogTarget; size?: 'xs' | 'sm' }) {
  const { t } = useExtTranslations();
  const [opened, setOpened] = useState(false);
  return (
    <>
      <Button
        size={size}
        variant='default'
        leftSection={<FontAwesomeIcon icon={faFileLines} />}
        onClick={() => setOpened(true)}
      >
        {t('content.changelog.button', {})}
      </Button>
      <Modal
        className='mcm-root'
        opened={opened}
        onClose={() => setOpened(false)}
        title={t('content.changelog.title', { name: target.title })}
        size='xl'
      >
        {opened && <ChangelogBody target={target} />}
      </Modal>
    </>
  );
}
