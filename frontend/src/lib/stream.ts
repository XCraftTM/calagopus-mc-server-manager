import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useSyncExternalStore } from 'react';
import { base, qk } from './api.ts';
import { usePageVisible } from './browser.ts';

/** Topics a stream delivers right now (`<server>|<topic>`): their polling pauses meanwhile. */
const live = new Set<string>();
const watchers = new Set<() => void>();

function setLive(server: string, topic: string, on: boolean) {
  const key = `${server}|${topic}`;
  if (live.has(key) === on) return;
  if (on) live.add(key);
  else live.delete(key);
  for (const w of watchers) w();
}

export const isLive = (server: string, topic: string) => live.has(`${server}|${topic}`);

/** Whether a topic arrives over the stream right now (`false`: the page polls for it). */
export function useIsLive(server: string, topic: string) {
  return useSyncExternalStore(
    (cb) => {
      watchers.add(cb);
      return () => watchers.delete(cb);
    },
    () => isLive(server, topic),
    () => false,
  );
}

/** First wait before a closed stream is opened again; doubles up to `RETRY_MAX`. */
const RETRY_MIN = 1000;
const RETRY_MAX = 30_000;

/** The query an answer of a topic belongs to (the same data the GET route returns). */
function queryKey(server: string, topic: string) {
  if (topic === 'players') return qk(server, 'players');
  if (topic.startsWith('player:')) return qk(server, 'player', topic.slice('player:'.length));
  if (topic === 'world') return qk(server, 'world');
  if (topic === 'positions') return qk(server, 'positions');
  return null;
}

/**
 * Follows topics (`players`, `player:<uuid>`, `world`, `positions`) over one Server-Sent Events stream and puts every
 * answer into the query cache. While it delivers, the queries stop polling; when it breaks they poll
 * again until it is back. The browser reconnects by itself after a network error; after an answer it
 * gives up on (an error status while the panel restarts, a proxy's error page) the stream is opened
 * again here, waiting a little longer each time. A background tab closes the stream (the server stops
 * sending positions nobody sees) and opens it again when it is shown.
 */
export function useLiveStream(server: string, topics: string[]) {
  const client = useQueryClient();
  const key = topics.join(',');
  const visible = usePageVisible();
  useEffect(() => {
    if (!key || !visible || typeof EventSource === 'undefined') return;
    const list = key.split(',');
    let source: EventSource | null = null;
    let timer: number | undefined;
    let wait = RETRY_MIN;
    let stopped = false;
    const off = () => {
      for (const t of list) setLive(server, t, false);
      // fast positions are never fetched: old ones would freeze everybody where the stream stopped
      if (list.includes('positions')) client.setQueryData(qk(server, 'positions'), null);
    };
    const connect = () => {
      const es = new EventSource(`${base(server)}/stream?topics=${encodeURIComponent(key)}`);
      source = es;
      for (const topic of list) {
        es.addEventListener(topic, (e) => {
          const qkey = queryKey(server, topic);
          if (!qkey) return;
          try {
            client.setQueryData(qkey, JSON.parse((e as MessageEvent<string>).data));
            setLive(server, topic, true);
            wait = RETRY_MIN;
          } catch {
            // a broken message: the next one is complete
          }
        });
      }
      es.onerror = () => {
        const wasLive = list.some((t) => isLive(server, t));
        // polling takes over until the stream is back
        off();
        if (wasLive) {
          for (const t of list) {
            const qkey = queryKey(server, t);
            if (qkey && t !== 'positions') void client.invalidateQueries({ queryKey: qkey });
          }
        }
        // CONNECTING: the browser retries by itself. CLOSED: it gave up, so this does it.
        if (es.readyState !== EventSource.CLOSED || stopped) return;
        es.close();
        window.clearTimeout(timer);
        timer = window.setTimeout(connect, wait);
        wait = Math.min(wait * 2, RETRY_MAX);
      };
    };
    connect();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      source?.close();
      off();
    };
  }, [server, key, client, visible]);
}

/** The `positions` topic: online players, several times a second. */
export interface LivePositions {
  players: { uuid: string; pos: [number, number, number]; yaw: number | null; dimension: string | null }[];
  live: boolean;
}

/** The latest fast positions (filled by a stream following `positions` only, never fetched). */
export function useLivePositions(server: string) {
  return useQuery<LivePositions | null>({ queryKey: qk(server, 'positions'), queryFn: () => null, enabled: false })
    .data;
}
