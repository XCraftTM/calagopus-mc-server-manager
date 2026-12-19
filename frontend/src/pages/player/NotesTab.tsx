import { faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import TextArea from '@/elements/input/TextArea.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import { useAuth } from '@/providers/AuthProvider.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, qk } from '../../lib/api.ts';
import { relativeTime, useServerUuid } from '../../lib/hooks.ts';
import { parseUtcMs } from '../../lib/locale.ts';
import type { Note } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

export default function NotesTab({ uuid }: { uuid: string }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const key = qk(server, 'notes', uuid);
  const { user } = useAuth();
  const { data, isLoading, error, refetch, isFetching } = useQuery({
    queryKey: key,
    queryFn: () => api.notes(server, uuid),
  });
  const [content, setContent] = useState('');
  const [saving, setSaving] = useState(false);
  /** somebody else's note, waiting for "yes, delete it" */
  const [asking, setAsking] = useState<Note | null>(null);
  const [deleting, setDeleting] = useState<string | null>(null);

  const remove = async (n: Note) => {
    if (deleting) return;
    setDeleting(n.uuid);
    try {
      await api.deleteNote(server, uuid, n.uuid);
      await client.invalidateQueries({ queryKey: key });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setDeleting(null);
    }
  };

  const add = async () => {
    setSaving(true);
    try {
      await api.addNote(server, uuid, content.trim());
      setContent('');
      client.invalidateQueries({ queryKey: key });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setSaving(false);
    }
  };

  return (
    <Stack>
      <Card withBorder>
        <Stack gap='xs'>
          <TextArea
            placeholder={t('notes.placeholder', {})}
            autosize
            minRows={2}
            maxLength={4000}
            value={content}
            onChange={(e) => setContent(e.currentTarget.value)}
          />
          <Group justify='flex-start'>
            <Button loading={saving} disabled={!content.trim()} onClick={add}>
              {t('notes.add', {})}
            </Button>
          </Group>
        </Stack>
      </Card>
      {isLoading ? (
        <Spinner.Centered />
      ) : error && !data ? (
        // not "no notes yet": they could not be read
        <Alert color='red' title={t('notes.loadFailed', {})}>
          <Stack gap='xs' align='flex-start'>
            <Text size='sm'>{httpErrorToHuman(error)}</Text>
            <Button size='compact-sm' variant='light' loading={isFetching} onClick={() => void refetch()}>
              {t('errors.retry', {})}
            </Button>
          </Stack>
        </Alert>
      ) : (data ?? []).length === 0 ? (
        <Text c='dimmed' size='sm'>
          {t('notes.empty', {})}
        </Text>
      ) : (
        data!.map((n) => (
          <Card key={n.uuid} withBorder>
            <Group justify='space-between' align='flex-start' wrap='nowrap'>
              <div className='min-w-0'>
                <Text size='sm' style={{ whiteSpace: 'pre-wrap' }}>
                  {n.content}
                </Text>
                <Text size='xs' c='dimmed' mt={4}>
                  {`${n.author_name} · ${relativeTime(parseUtcMs(n.created))}`}
                </Text>
              </div>
              <ActionIcon
                variant='subtle'
                color='red'
                aria-label={t('common.remove', {})}
                loading={deleting === n.uuid}
                // one's own note goes at once; a colleague's only after asking
                onClick={() => (n.author_uuid !== null && n.author_uuid === user?.uuid ? void remove(n) : setAsking(n))}
              >
                <FontAwesomeIcon icon={faTrash} />
              </ActionIcon>
            </Group>
          </Card>
        ))
      )}
      <ConfirmationModal
        className='mcm-root'
        opened={asking !== null}
        onClose={() => setAsking(null)}
        title={t('notes.deleteTitle', {})}
        confirm={t('common.remove', {})}
        onConfirmed={async () => {
          if (asking) await remove(asking);
          setAsking(null);
        }}
      >
        <Stack gap='xs'>
          <Text size='sm'>{t('notes.deleteText', { author: asking?.author_name ?? '' })}</Text>
          <Text size='sm' c='dimmed' lineClamp={4} style={{ whiteSpace: 'pre-wrap' }}>
            {asking?.content}
          </Text>
        </Stack>
      </ConfirmationModal>
    </Stack>
  );
}
