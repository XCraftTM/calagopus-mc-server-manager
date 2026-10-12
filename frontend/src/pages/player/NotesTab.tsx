import { faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import TextArea from '@/elements/input/TextArea.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, qk } from '../../lib/api.ts';
import { relativeTime, useServerUuid } from '../../lib/hooks.ts';
import { useExtTranslations } from '../../translations.ts';

export default function NotesTab({ uuid }: { uuid: string }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const key = qk(server, 'notes', uuid);
  const { data, isLoading } = useQuery({ queryKey: key, queryFn: () => api.notes(server, uuid) });
  const [content, setContent] = useState('');
  const [saving, setSaving] = useState(false);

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
                  {`${n.author_name} · ${relativeTime(new Date(`${n.created}Z`).getTime())}`}
                </Text>
              </div>
              <ActionIcon
                variant='subtle'
                color='red'
                aria-label={t('common.remove', {})}
                onClick={() =>
                  api
                    .deleteNote(server, uuid, n.uuid)
                    .then(() => client.invalidateQueries({ queryKey: key }))
                    .catch((e) => addToast(httpErrorToHuman(e), 'error'))
                }
              >
                <FontAwesomeIcon icon={faTrash} />
              </ActionIcon>
            </Group>
          </Card>
        ))
      )}
    </Stack>
  );
}
