import { faComments, faEnvelope, faPaperPlane, faXmark } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useEffect, useMemo, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useAuth } from '@/providers/AuthProvider.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api } from '../lib/api.ts';
import { closeTabWithFocus, isSubmitEnter } from '../lib/browser.ts';
import { parseFormatted, plainFormatted } from '../lib/format.ts';
import { usePlayers, useServerUuid } from '../lib/hooks.ts';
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

export interface ChatPeer {
  uuid: string;
  name: string;
}

/**
 * The server's chat, polled once for every tab: players, panel users, and private messages
 * between panel users and players (`/panelreply` with the helper).
 */
function useChatFeed() {
  const server = useServerUuid();
  const { user } = useAuth();
  const { addToast } = useToast();
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [source, setSource] = useState<'plugin' | 'log' | null>(null);
  const [failed, setFailed] = useState(false);
  const since = useRef(0);
  // our own messages show at once and are replaced by the server's copy when it arrives
  const [pending, setPending] = useState<ChatMessage[]>([]);
  const pollNow = useRef<() => void>(() => undefined);

  // poll while visible; messages are merged by id (the log source repeats our own messages until they age out)
  useEffect(() => {
    let alive = true;
    let timer = 0;
    since.current = 0;
    setMessages([]);
    const schedule = () => {
      if (!alive || document.hidden) return;
      timer = window.setTimeout(() => void poll(), POLL_MS);
    };
    const poll = async () => {
      window.clearTimeout(timer);
      if (document.hidden) return;
      try {
        const h = await api.chat(server, since.current);
        if (!alive) return;
        setSource(h.source);
        setFailed(false);
        since.current = h.last;
        const confirmed = h.messages.filter((m) => m.kind === 'panel' || m.kind === 'private_out');
        setPending((p) => {
          const left = p.filter(
            (x) =>
              Date.now() - x.t <= 10_000 &&
              !confirmed.some((c) => c.kind === x.kind && c.name === x.name && c.message === x.message),
          );
          return left.length === p.length ? p : left;
        });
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
      schedule();
    };
    const onVisibility = () => {
      if (document.hidden) {
        window.clearTimeout(timer);
      } else {
        void poll();
      }
    };
    document.addEventListener('visibilitychange', onVisibility);
    pollNow.current = () => void poll();
    if (!document.hidden) void poll();
    return () => {
      alive = false;
      window.clearTimeout(timer);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [server]);

  const all = useMemo(
    () => (pending.length ? [...messages, ...pending].sort((a, b) => a.t - b.t) : messages),
    [messages, pending],
  );

  /** Sends to everyone, or privately to `to`; resolves false when it failed (the text stays). */
  const send = async (message: string, component: TextComponent | null, to: ChatPeer | null) => {
    const local: ChatMessage = {
      id: -Date.now(),
      t: Date.now(),
      kind: to ? 'private_out' : 'panel',
      uuid: null,
      name: user?.username ?? '',
      message,
      component,
      target: to?.uuid ?? null,
      target_name: to?.name ?? null,
    };
    setPending((p) => [...p, local]);
    try {
      const formatted = (component ?? undefined) as Parameters<typeof api.sendChat>[2];
      if (to) await api.sendPrivate(server, to.uuid, to.name, message, formatted);
      else await api.sendChat(server, message, formatted);
      pollNow.current();
      since.current = Math.max(0, since.current - 1);
      return true;
    } catch (e) {
      setPending((p) => p.filter((x) => x !== local));
      addToast(httpErrorToHuman(e), 'error');
      return false;
    }
  };

  return { all, source, failed, send };
}

type Feed = ReturnType<typeof useChatFeed>;

const isGlobal = (m: ChatMessage) => m.kind === 'player' || m.kind === 'panel';
/** A conversation with one player: private messages both ways, and what they say in public. */
const isWith = (peer: ChatPeer) => (m: ChatMessage) =>
  (m.kind === 'private_out' && m.target === peer.uuid) ||
  (m.kind === 'private_in' && m.uuid === peer.uuid) ||
  (m.kind === 'player' && (m.uuid ? m.uuid === peer.uuid : m.name.toLowerCase() === peer.name.toLowerCase()));

function ChatLine({ m, peerView }: { m: ChatMessage; peerView: boolean }) {
  const { t } = useExtTranslations();
  const body = <FormattedSpans component={m.component ?? m.message} />;
  return (
    <div
      className={`mcm-chat-line ${m.kind === 'panel' ? 'mcm-chat-panel' : ''} ${m.kind.startsWith('private') ? 'mcm-chat-private' : ''} ${peerView && m.kind === 'player' ? 'mcm-chat-public' : ''} ${m.id < 0 ? 'mcm-chat-pending' : ''}`}
    >
      <span className='mcm-chat-time'>{formatTime(m.t)}</span>
      {m.kind === 'panel' || m.kind === 'private_out' ? (
        <span className='mcm-chat-tag'>[Panel]</span>
      ) : (
        <PlayerHead uuid={m.uuid ?? '00000000-0000-0000-0000-000000000000'} name={m.name} size={18} />
      )}
      <span className='mcm-chat-text'>
        {m.kind === 'private_out' ? (
          <b>{peerView ? `${m.name}: ` : `${m.name} → ${m.target_name ?? '?'}: `}</b>
        ) : m.kind === 'private_in' ? (
          <b>{`${m.name} → ${t('chat.panel', {})}: `}</b>
        ) : (
          <>
            <b>{`<${m.name}>`}</b>{' '}
          </>
        )}
        {body}
        {peerView && m.kind === 'player' && <span className='mcm-chat-scope'>{` · ${t('chat.public', {})}`}</span>}
      </span>
    </div>
  );
}

function ChatPane({ feed, peer, online }: { feed: Feed; peer: ChatPeer | null; online: boolean }) {
  const { t } = useExtTranslations();
  const { user } = useAuth();
  const [text, setText] = useState('');
  const [sending, setSending] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const miniMessage = useMiniMessage();

  const shown = useMemo(() => feed.all.filter(peer ? isWith(peer) : isGlobal), [feed.all, peer]);

  // follow new messages unless the user scrolled up
  useEffect(() => {
    const el = list.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [shown]);
  useEffect(() => {
    stick.current = true;
    const el = list.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [peer?.uuid]);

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
    stick.current = true;
    setText('');
    setSending(true);
    const ok = await feed.send(message, formatted, peer);
    if (!ok) setText(raw);
    setSending(false);
  };

  const disabled = !!peer && !online;
  return (
    <div className='mcm-chat-pane'>
      <div
        ref={list}
        className='mcm-chat'
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
        }}
      >
        {shown.length === 0 ? (
          <Text size='xs' c='dimmed' className='mcm-chat-empty'>
            {peer
              ? feed.source === 'log'
                ? t('chat.privateEmptyLog', { name: peer.name })
                : t('chat.privateEmpty', { name: peer.name })
              : t('chat.empty', {})}
          </Text>
        ) : (
          shown.map((m) => <ChatLine key={`${m.kind}:${m.id}`} m={m} peerView={!!peer} />)
        )}
      </div>
      {formatted && (
        <div className='mcm-formatted-preview mcm-chat-preview'>
          <McText component={formatted} scale={1} />
        </div>
      )}
      <div className='mcm-chat-input'>
        <TextInput
          size='xs'
          className='flex-1'
          placeholder={
            disabled
              ? t('chat.offline', { name: peer!.name })
              : peer
                ? t('chat.privatePlaceholder', { name: peer.name })
                : t('chat.placeholder', { name: user?.username ?? '' })
          }
          disabled={disabled}
          value={text}
          maxLength={256}
          onChange={(e) => setText(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (isSubmitEnter(e)) void send();
          }}
        />
        <ActionIcon
          size='lg'
          aria-label={t('chat.send', {})}
          loading={sending}
          disabled={!text.trim() || disabled}
          onClick={() => void send()}
        >
          <FontAwesomeIcon icon={faPaperPlane} />
        </ActionIcon>
      </div>
    </div>
  );
}

/** Conversations kept open for this browser session (per server), remembering closed ones so old messages don't reopen them. */
function usePinned(server: string) {
  const key = `mcm-chat-pinned-${server}`;
  const dismissedKey = `mcm-chat-dismissed-${server}`;
  const [pinned, setPinned] = useState<ChatPeer[]>(() => {
    try {
      const parsed: unknown = JSON.parse(sessionStorage.getItem(key) ?? '[]');
      return Array.isArray(parsed) ? (parsed as ChatPeer[]) : [];
    } catch {
      return [];
    }
  });
  const dismissed = useRef<Record<string, number>>(
    (() => {
      try {
        const parsed: unknown = JSON.parse(sessionStorage.getItem(dismissedKey) ?? '{}');
        return parsed && typeof parsed === 'object' && !Array.isArray(parsed)
          ? (parsed as Record<string, number>)
          : {};
      } catch {
        return {};
      }
    })(),
  );
  const savePinned = (next: ChatPeer[]) => {
    try {
      sessionStorage.setItem(key, JSON.stringify(next));
    } catch {
      // private mode: only for this page
    }
  };
  const saveDismissed = () => {
    try {
      sessionStorage.setItem(dismissedKey, JSON.stringify(dismissed.current));
    } catch {
      // private mode
    }
  };
  return {
    pinned,
    dismissed,
    pinAll: (peers: ChatPeer[]) => {
      if (!peers.length) return;
      setPinned((prev) => {
        const added = peers.filter((p) => !prev.some((x) => x.uuid === p.uuid));
        if (!added.length) return prev;
        const next = [...prev, ...added];
        savePinned(next);
        return next;
      });
    },
    unpin: (uuid: string, throughTimestamp: number) => {
      dismissed.current[uuid] = Math.max(dismissed.current[uuid] ?? 0, throughTimestamp);
      saveDismissed();
      setPinned((prev) => {
        const next = prev.filter((x) => x.uuid !== uuid);
        savePinned(next);
        return next;
      });
    },
  };
}

/**
 * The chat docked under the player list: the server's chat, the open player's private chat, and
 * every conversation the panel user has written in (kept while switching players).
 */
export default function ChatDock({ current }: { current: ChatPeer | null }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const feed = useChatFeed();
  const { data: players } = usePlayers();
  const { pinned, dismissed, pinAll, unpin } = usePinned(server);
  const [tab, setTab] = useState<string>(current ? current.uuid : 'global');
  const seen = useRef<Record<string, number>>({});
  const prevCurrent = useRef(current?.uuid ?? null);

  // a conversation the panel user wrote in, or a player answered in, stays open (unless closed after that message)
  useEffect(() => {
    const toPin = new Map<string, ChatPeer>();
    for (const m of feed.all) {
      if (m.kind === 'private_out' && m.target && m.id >= 0 && m.t > (dismissed.current[m.target] ?? 0))
        toPin.set(m.target, { uuid: m.target, name: m.target_name ?? m.target.slice(0, 8) });
      if (m.kind === 'private_in' && m.uuid && m.t > (dismissed.current[m.uuid] ?? 0))
        toPin.set(m.uuid, { uuid: m.uuid, name: m.name });
    }
    if (toPin.size) pinAll([...toPin.values()]);
  }, [feed.all]);

  const tabs: ChatPeer[] = useMemo(() => {
    const list = [...pinned];
    if (current && !list.some((p) => p.uuid === current.uuid)) list.push(current);
    return list;
  }, [pinned, current]);

  // opening another player: their private chat, unless the open tab is a kept conversation
  useEffect(() => {
    const prev = prevCurrent.current;
    prevCurrent.current = current?.uuid ?? null;
    if (current && prev !== current.uuid && tab === prev) setTab(current.uuid);
    else if (tab !== 'global' && !tabs.some((p) => p.uuid === tab)) setTab(current?.uuid ?? 'global');
  }, [current?.uuid, tabs]);

  const peer = tab === 'global' ? null : (tabs.find((p) => p.uuid === tab) ?? null);
  const online = !!peer && !!players?.players.find((p) => p.uuid === peer.uuid)?.online;

  // unread markers: private messages from a player since their tab was last open
  const last = (uuid: string) =>
    feed.all.reduce((acc, m) => (m.kind === 'private_in' && m.uuid === uuid ? Math.max(acc, m.t) : acc), 0);
  const lastAny = (uuid: string) =>
    feed.all.reduce(
      (acc, m) =>
        (m.kind === 'private_in' && m.uuid === uuid) || (m.kind === 'private_out' && m.target === uuid)
          ? Math.max(acc, m.t)
          : acc,
      0,
    );
  const closePeer = (uuid: string) => unpin(uuid, Math.max(Date.now(), lastAny(uuid)));
  if (peer) seen.current[peer.uuid] = Math.max(seen.current[peer.uuid] ?? 0, last(peer.uuid));

  return (
    <div className='mcm-chat-dock'>
      <div className='mcm-chat-tabs' role='tablist'>
        <button
          type='button'
          role='tab'
          aria-selected={tab === 'global'}
          className={`mcm-chat-tab ${tab === 'global' ? 'mcm-chat-tab-active' : ''}`}
          onClick={() => setTab('global')}
        >
          <FontAwesomeIcon icon={faComments} />
          <span>{t('chat.global', {})}</span>
        </button>
        {tabs.map((p) => {
          const isPinned = pinned.some((x) => x.uuid === p.uuid);
          const unread = p.uuid !== tab && last(p.uuid) > (seen.current[p.uuid] ?? 0);
          return (
            <button
              key={p.uuid}
              type='button'
              role='tab'
              aria-selected={tab === p.uuid}
              className={`mcm-chat-tab ${tab === p.uuid ? 'mcm-chat-tab-active' : ''}`}
              onClick={() => setTab(p.uuid)}
              // a pinned conversation closes with Delete or a middle click; the × is only for the mouse,
              // since a button inside the tab would be a control inside a control
              aria-keyshortcuts={isPinned ? 'Delete' : undefined}
              onKeyDown={(e) => {
                if (!isPinned || e.key !== 'Delete') return;
                e.preventDefault();
                closeTabWithFocus(e.currentTarget, () => closePeer(p.uuid));
              }}
              onAuxClick={(e) => {
                if (isPinned && e.button === 1) closePeer(p.uuid);
              }}
            >
              {isPinned ? <PlayerHead uuid={p.uuid} name={p.name} size={14} /> : <FontAwesomeIcon icon={faEnvelope} />}
              <span className='mcm-chat-tab-name'>{p.name}</span>
              {unread && <span className='mcm-chat-unread' />}
              {isPinned && (
                <Tooltip label={t('chat.closeConversation', {})}>
                  <span
                    aria-hidden='true'
                    className='mcm-tab-close'
                    onClick={(e) => {
                      e.stopPropagation();
                      closePeer(p.uuid);
                    }}
                  >
                    <FontAwesomeIcon icon={faXmark} size='xs' />
                  </span>
                </Tooltip>
              )}
            </button>
          );
        })}
      </div>
      {feed.failed && (
        <Text size='xs' c='red' px='xs'>
          {t('chat.failed', {})}
        </Text>
      )}
      <ChatPane feed={feed} peer={peer} online={online} />
    </div>
  );
}
