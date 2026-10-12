import { faPaperPlane } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useEffect, useMemo, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { useAuth } from '@/providers/AuthProvider.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api } from '../lib/api.ts';
import { parseFormatted, plainFormatted } from '../lib/format.ts';
import { useServerUuid } from '../lib/hooks.ts';
import { formatTime } from '../lib/locale.ts';
import { colorHex, flatten } from '../lib/text.ts';
import type { ChatMessage, TextComponent } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import { useMiniMessage } from './FormattedInput.tsx';
import McText from './McText.tsx';
import { PlayerHead } from './Skin.tsx';

const POLL_MS = 3000;

/** Styled text as HTML (wraps with the chat), for formatted messages and `§` codes. */
function FormattedSpans({ component }: { component: TextComponent }) {
  const segs = flatten(component, null);
  return (
    <>
      {segs.map((s, i) => (
        <span
          key={i}
          style={{
            color: s.color ? colorHex(s.color) : undefined,
            fontWeight: s.bold ? 700 : undefined,
            fontStyle: s.italic ? 'italic' : undefined,
            textDecoration:
              [s.underlined && 'underline', s.strikethrough && 'line-through'].filter(Boolean).join(' ') || undefined,
          }}
        >
          {s.text}
        </span>
      ))}
    </>
  );
}

/** The server's chat (players only, no other console output) with a box to talk as yourself. */
export default function ChatView() {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { user } = useAuth();
  const { addToast } = useToast();
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [source, setSource] = useState<'plugin' | 'log' | null>(null);
  const [failed, setFailed] = useState(false);
  const [text, setText] = useState('');
  const [sending, setSending] = useState(false);
  const since = useRef(0);
  const list = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const miniMessage = useMiniMessage();

  // our own messages show at once and are replaced by the server's copy when it arrives
  const [pending, setPending] = useState<ChatMessage[]>([]);
  const pollNow = useRef<() => void>(() => undefined);

  // poll; messages are merged by id (the log source repeats our own messages until they age out)
  useEffect(() => {
    let alive = true;
    let timer = 0;
    since.current = 0;
    setMessages([]);
    const poll = async () => {
      window.clearTimeout(timer);
      try {
        const h = await api.chat(server, since.current);
        if (!alive) return;
        setSource(h.source);
        setFailed(false);
        since.current = h.last;
        if (h.messages.length) {
          const confirmed = h.messages.filter((m) => m.kind === 'panel');
          if (confirmed.length)
            setPending((p) => p.filter((x) => !confirmed.some((c) => c.name === x.name && c.message === x.message)));
        }
        // anything the server never echoed back (e.g. cleaned up differently) goes after a while
        setPending((p) => (p.some((x) => Date.now() - x.t > 10_000) ? p.filter((x) => Date.now() - x.t <= 10_000) : p));
        if (h.messages.length) {
          setMessages((old) => {
            const byId = new Map(old.map((m) => [`${m.kind}:${m.id}`, m]));
            for (const m of h.messages) byId.set(`${m.kind}:${m.id}`, m);
            return [...byId.values()].sort((a, b) => a.t - b.t || a.id - b.id).slice(-500);
          });
        }
      } catch {
        if (alive) setFailed(true);
      }
      if (alive) timer = window.setTimeout(poll, POLL_MS);
    };
    pollNow.current = () => void poll();
    void poll();
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [server]);

  const shown = useMemo(
    () => (pending.length ? [...messages, ...pending].sort((a, b) => a.t - b.t) : messages),
    [messages, pending],
  );

  // follow new messages unless the user scrolled up
  useEffect(() => {
    const el = list.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [shown]);

  const formatted = useMemo(() => {
    const raw = text.trim();
    // only when the message uses codes or tags
    if (!/[&§][0-9a-fk-orx#]|<[a-z!#/]/i.test(raw)) return null;
    return parseFormatted(raw, { miniMessage });
  }, [text, miniMessage]);

  const send = async () => {
    const raw = text.trim();
    if (!raw || sending) return;
    const message = formatted ? plainFormatted(raw, miniMessage).trim() || raw : raw;
    const local: ChatMessage = {
      id: -Date.now(),
      t: Date.now(),
      kind: 'panel',
      uuid: null,
      name: user?.username ?? '',
      message,
      component: formatted,
    };
    setPending((p) => [...p, local]);
    stick.current = true;
    setText('');
    setSending(true);
    try {
      await api.sendChat(server, message, formatted ?? undefined);
      pollNow.current();
      since.current = Math.max(0, since.current - 1);
    } catch (e) {
      setPending((p) => p.filter((x) => x !== local));
      setText(raw);
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setSending(false);
    }
  };

  return (
    <Stack>
      {source === 'log' && (
        <Alert color='gray'>
          <Text size='sm'>{t('chat.fromLog', {})}</Text>
        </Alert>
      )}
      {failed && <Alert color='red'>{t('chat.failed', {})}</Alert>}
      <Card withBorder padding={0}>
        <div
          ref={list}
          className='mcm-chat'
          onScroll={(e) => {
            const el = e.currentTarget;
            stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
          }}
        >
          {shown.length === 0 ? (
            <Text size='sm' c='dimmed' className='mcm-chat-empty'>
              {t('chat.empty', {})}
            </Text>
          ) : (
            shown.map((m) => (
              <div
                key={`${m.kind}:${m.id}`}
                className={`mcm-chat-line ${m.kind === 'panel' ? 'mcm-chat-panel' : ''} ${m.id < 0 ? 'mcm-chat-pending' : ''}`}
              >
                <span className='mcm-chat-time'>{formatTime(m.t)}</span>
                {m.kind === 'panel' ? (
                  <span className='mcm-chat-tag'>[Panel]</span>
                ) : (
                  <PlayerHead uuid={m.uuid ?? '00000000-0000-0000-0000-000000000000'} name={m.name} size={18} />
                )}
                <span className='mcm-chat-text'>
                  <b>{`<${m.name}>`}</b> <FormattedSpans component={m.component ?? m.message} />
                </span>
              </div>
            ))
          )}
        </div>
      </Card>
      {formatted && (
        <div className='mcm-formatted-preview'>
          <McText component={formatted} scale={2} />
        </div>
      )}
      <Group gap='xs' wrap='nowrap'>
        <TextInput
          className='flex-1'
          placeholder={t('chat.placeholder', { name: user?.username ?? '' })}
          value={text}
          maxLength={256}
          onChange={(e) => setText(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void send();
          }}
        />
        <Button
          leftSection={<FontAwesomeIcon icon={faPaperPlane} />}
          loading={sending}
          disabled={!text.trim()}
          onClick={() => void send()}
        >
          {t('chat.send', {})}
        </Button>
      </Group>
    </Stack>
  );
}
