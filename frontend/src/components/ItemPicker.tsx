import { faMagnifyingGlass } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { memo, useEffect, useMemo, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { api, qk } from '../lib/api.ts';
import { isSubmitEnter } from '../lib/browser.ts';
import { idPath, itemName, useGameLang } from '../lib/gameData.ts';
import { useServerUuid } from '../lib/hooks.ts';
import { useExtTranslations } from '../translations.ts';
import { viewFromSpec } from './ItemBuilder.tsx';
import ItemIcon from './ItemIcon.tsx';
import ItemTooltip from './ItemTooltip.tsx';

const ID_RE = /^[a-z0-9_.-]+:[a-z0-9_./-]+$/;

/** One cell; its icon renders once the cell scrolls into view (the full list has ~1500 items). */
const Cell = memo(function Cell({
  id,
  selected,
  observer,
  onPick,
  onHover,
}: {
  id: string;
  selected: boolean;
  observer: IntersectionObserver | null;
  onPick: (id: string) => void;
  onHover: (h: { id: string; x: number; y: number } | null) => void;
}) {
  const ref = useRef<HTMLButtonElement>(null);
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el || !observer || visible) return;
    (el as HTMLButtonElement & { mcmShow?: () => void }).mcmShow = () => setVisible(true);
    observer.observe(el);
    return () => observer.unobserve(el);
  }, [observer, visible]);
  const item = useMemo(() => viewFromSpec({ id, count: 1 }), [id]);
  return (
    <button
      ref={ref}
      type='button'
      className={`mcm-slot mcm-picker-cell ${selected ? 'mcm-slot-selected' : ''}`}
      aria-label={id}
      onClick={() => onPick(id)}
      onMouseMove={(e) => onHover({ id, x: e.clientX, y: e.clientY })}
      onMouseLeave={() => onHover(null)}
    >
      {visible && <ItemIcon item={item} size={32} />}
    </button>
  );
});

/** Every item of the game (and the server's mods) as icons, with search and the game's tooltip on hover. */
export default function ItemPicker({
  opened,
  value,
  onClose,
  onPick,
}: {
  opened: boolean;
  value?: string | null;
  onClose: () => void;
  onPick: (id: string) => void;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const lang = useGameLang();
  const [query, setQuery] = useState('');
  const [hover, setHover] = useState<{ id: string; x: number; y: number } | null>(null);
  const [limit, setLimit] = useState(180);
  const grid = useRef<HTMLDivElement>(null);
  const [observer, setObserver] = useState<IntersectionObserver | null>(null);

  const { data: ids, isLoading, error } = useQuery({
    queryKey: qk(server, 'item-ids'),
    queryFn: () => api.itemIds(server),
    staleTime: Infinity,
    enabled: opened,
  });

  useEffect(() => {
    if (!opened) {
      setHover(null);
      return;
    }
    setQuery('');
    setLimit(180);
  }, [opened]);

  useEffect(() => {
    setLimit(180);
  }, [query]);

  // one observer for all cells, rooted in the scrolling grid
  useEffect(() => {
    if (!opened) return;
    const root = grid.current;
    const o = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (!e.isIntersecting) continue;
          (e.target as HTMLElement & { mcmShow?: () => void }).mcmShow?.();
          o.unobserve(e.target);
        }
      },
      { root, rootMargin: '200px' },
    );
    setObserver(o);
    return () => o.disconnect();
  }, [opened, ids]);

  const list = useMemo(() => {
    if (!ids) return [];
    const q = query
      .trim()
      .toLowerCase()
      .replace(/^minecraft:/, '');
    const named = ids.map((id) => ({ id, name: itemName(lang, id) }));
    const hits = q ? named.filter((o) => o.id.includes(q) || o.name.toLowerCase().includes(q)) : named;
    // vanilla first in the game's order of names, then mods by namespace
    return hits.sort(
      (a, b) =>
        Number(!a.id.startsWith('minecraft:')) - Number(!b.id.startsWith('minecraft:')) ||
        a.id.split(':')[0].localeCompare(b.id.split(':')[0]) ||
        a.name.localeCompare(b.name),
    );
  }, [ids, query, lang]);

  const custom = query.trim().toLowerCase();
  const pick = (id: string) => {
    setHover(null);
    onPick(id);
    onClose();
  };

  return (
    <Modal className='mcm-root' opened={opened} onClose={onClose} title={t('builder.pickItem', {})} size='xl'>
      <TextInput
        leftSection={<FontAwesomeIcon icon={faMagnifyingGlass} />}
        placeholder={t('builder.searchItems', {})}
        value={query}
        onChange={(e) => setQuery(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (isSubmitEnter(e) && list.length > 0) pick(list[0].id);
        }}
        data-autofocus
      />
      <Group justify='space-between' my='xs'>
        <Text size='xs' c='dimmed'>
          {t('builder.itemCount', { count: String(list.length) })}
        </Text>
        {ID_RE.test(custom) && !ids?.includes(custom) && (
          <Button size='compact-xs' variant='light' onClick={() => pick(custom)}>
            {t('builder.useId', { id: custom })}
          </Button>
        )}
      </Group>
      <div
        ref={grid}
        className='mcm-picker-grid'
        onScroll={(e) => {
          setHover(null);
          const el = e.currentTarget;
          if (limit < list.length && el.scrollTop + el.clientHeight >= el.scrollHeight - 240) {
            setLimit((n) => Math.min(list.length, n + 180));
          }
        }}
      >
        {isLoading && <Spinner.Centered />}
        {error && <Alert color='red'>{httpErrorToHuman(error)}</Alert>}
        {!isLoading &&
          !error &&
          list.slice(0, limit).map((o) => (
            <Cell key={o.id} id={o.id} selected={o.id === value} observer={observer} onPick={pick} onHover={setHover} />
          ))}
        {!isLoading && !error && ids && list.length === 0 && (
          <Text size='sm' c='dimmed' p='sm'>
            {t('builder.noItems', {})}
          </Text>
        )}
      </div>
      {hover && <ItemTooltip item={viewFromSpec({ id: hover.id, count: 1 })} x={hover.x} y={hover.y} />}
      <Text size='xs' c='dimmed' mt='xs'>
        {value ? `${itemName(lang, value)} (${idPath(value)})` : ''}
      </Text>
    </Modal>
  );
}
