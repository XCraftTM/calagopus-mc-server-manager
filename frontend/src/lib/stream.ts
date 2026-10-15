import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect } from 'react';
import { base, qk } from './api.ts';

/** Topics a stream delivers right now (`<server>|<topic>`): their polling pauses meanwhile. */
const live = new Set<string>();

export const isLive = (server: string, topic: string) => live.has(`${server}|${topic}`);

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
 * again until the browser has reconnected.
 */
export function useLiveStream(server: string, topics: string[]) {
  const client = useQueryClient();
  const key = topics.join(',');
  useEffect(() => {
    if (!key || typeof EventSource === 'undefined') return;
    const list = key.split(',');
    const source = new EventSource(`${base(server)}/stream?topics=${encodeURIComponent(key)}`);
    const off = () => {
      for (const t of list) live.delete(`${server}|${t}`);
    };
    for (const topic of list) {
      source.addEventListener(topic, (e) => {
        const qkey = queryKey(server, topic);
        if (!qkey) return;
        try {
          client.setQueryData(qkey, JSON.parse((e as MessageEvent<string>).data));
          live.add(`${server}|${topic}`);
        } catch {
          // a broken message: the next one is complete
        }
      });
    }
    source.onerror = () => {
      // polling takes over until the stream is back
      off();
      for (const t of list) {
        const qkey = queryKey(server, t);
        if (qkey) void client.invalidateQueries({ queryKey: qkey });
      }
    };
    return () => {
      source.close();
      off();
    };
  }, [server, key, client]);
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
