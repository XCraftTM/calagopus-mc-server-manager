import { faChevronDown, faChevronRight, faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useState } from 'react';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Select from '@/elements/input/Select.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import type { NbtNode, NbtType } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

const TYPES: NbtType[] = [
  'byte',
  'short',
  'int',
  'long',
  'float',
  'double',
  'string',
  'byte_array',
  'int_array',
  'long_array',
  'list',
  'compound',
];
const SHORT: Record<NbtType, string> = {
  byte: 'B',
  short: 'S',
  int: 'I',
  long: 'L',
  float: 'F',
  double: 'D',
  string: 'T',
  byte_array: '[B]',
  int_array: '[I]',
  long_array: '[L]',
  list: '[ ]',
  compound: '{ }',
};

export function emptyNode(type: NbtType): NbtNode {
  switch (type) {
    case 'string':
      return { type, value: '' };
    case 'long':
      return { type, value: '0' };
    case 'list':
    case 'byte_array':
    case 'int_array':
    case 'long_array':
    case 'compound':
      return { type, value: [] };
    default:
      return { type, value: 0 };
  }
}

function isContainer(n: NbtNode) {
  return n.type === 'compound' || n.type === 'list';
}

/** One scalar value as text, checked per type when typed. */
function ScalarInput({ node, onChange }: { node: NbtNode; onChange: (n: NbtNode) => void }) {
  const [text, setText] = useState(
    Array.isArray(node.value) ? (node.value as unknown[]).join(', ') : String(node.value),
  );
  const [error, setError] = useState(false);
  const commit = (raw: string) => {
    let value: unknown = raw;
    switch (node.type) {
      case 'string':
        value = raw;
        break;
      case 'long':
        value = raw.trim();
        if (!/^-?\d+$/.test(raw.trim())) return setError(true);
        break;
      case 'float':
      case 'double':
        value = Number(raw);
        if (raw.trim() === '' || Number.isNaN(value)) return setError(true);
        break;
      case 'byte_array':
      case 'int_array':
      case 'long_array': {
        const parts = raw
          .split(/[\s,]+/)
          .map((p) => p.trim())
          .filter(Boolean);
        if (parts.some((p) => !/^-?\d+$/.test(p))) return setError(true);
        value = node.type === 'long_array' ? parts : parts.map(Number);
        break;
      }
      default: {
        const n = Number(raw);
        const range = { byte: 127, short: 32767, int: 2147483647 }[node.type as 'byte' | 'short' | 'int'];
        if (!/^-?\d+$/.test(raw.trim()) || n > range || n < -range - 1) return setError(true);
        value = n;
      }
    }
    setError(false);
    onChange({ type: node.type, value });
  };
  return (
    <TextInput
      size='xs'
      className='mcm-nbt-input'
      value={text}
      error={error}
      onChange={(e) => {
        setText(e.currentTarget.value);
        commit(e.currentTarget.value);
      }}
    />
  );
}

function AddRow({ list, onAdd }: { list: NbtNode | null; onAdd: (key: string, n: NbtNode) => void }) {
  const { t } = useExtTranslations();
  const [key, setKey] = useState('');
  // a list's elements share one type
  const fixed =
    list && list.type === 'list' && (list.value as NbtNode[]).length > 0 ? (list.value as NbtNode[])[0].type : null;
  const [type, setType] = useState<NbtType>(fixed ?? 'string');
  const needsKey = !list;
  return (
    <Group gap={6} wrap='nowrap' className='mcm-nbt-add'>
      {needsKey && (
        <TextInput
          size='xs'
          placeholder={t('configs.nbt.key', {})}
          value={key}
          onChange={(e) => setKey(e.currentTarget.value)}
        />
      )}
      <Select
        size='xs'
        className='w-32'
        value={fixed ?? type}
        disabled={!!fixed}
        onChange={(v) => v && setType(v as NbtType)}
        data={TYPES.map((tp) => ({ value: tp, label: tp }))}
      />
      <ActionIcon
        size='sm'
        variant='light'
        aria-label={t('configs.nbt.add', {})}
        disabled={needsKey && !key}
        onClick={() => {
          onAdd(key, emptyNode(fixed ?? type));
          setKey('');
        }}
      >
        <FontAwesomeIcon icon={faPlus} />
      </ActionIcon>
    </Group>
  );
}

function NodeRow({
  name,
  node,
  depth,
  onChange,
  onRemove,
  readOnly,
}: {
  name: string;
  node: NbtNode;
  depth: number;
  onChange: (n: NbtNode) => void;
  onRemove?: () => void;
  readOnly: boolean;
}) {
  const { t } = useExtTranslations();
  const [open, setOpen] = useState(depth < 1);
  const container = isContainer(node);
  const children: [string, NbtNode][] =
    node.type === 'compound'
      ? (node.value as [string, NbtNode][])
      : node.type === 'list'
        ? (node.value as NbtNode[]).map((n, i) => [String(i), n])
        : [];
  const setChild = (i: number, n: NbtNode) => {
    if (node.type === 'compound') {
      const v = [...(node.value as [string, NbtNode][])];
      v[i] = [v[i][0], n];
      onChange({ type: 'compound', value: v });
    } else {
      const v = [...(node.value as NbtNode[])];
      v[i] = n;
      onChange({ type: 'list', value: v });
    }
  };
  const removeChild = (i: number) => {
    const v = [...(node.value as unknown[])];
    v.splice(i, 1);
    onChange({ type: node.type, value: v });
  };
  return (
    <div>
      <div className='mcm-nbt-row' style={{ paddingLeft: depth * 16 }}>
        {container ? (
          <button type='button' className='mcm-nbt-toggle' onClick={() => setOpen(!open)} aria-expanded={open}>
            <FontAwesomeIcon icon={open ? faChevronDown : faChevronRight} size='xs' />
          </button>
        ) : (
          <span className='mcm-nbt-toggle' />
        )}
        <span className={`mcm-nbt-type mcm-nbt-type-${node.type}`}>{SHORT[node.type]}</span>
        <Text size='sm' fw={500} className='mcm-nbt-key'>
          {name}
        </Text>
        {container ? (
          <Text size='xs' c='dimmed'>
            {t('configs.nbt.entries', { count: String(children.length) })}
          </Text>
        ) : readOnly ? (
          <Text size='sm' ff='monospace' className='mcm-nbt-value'>
            {Array.isArray(node.value) ? `[${(node.value as unknown[]).join(', ')}]` : String(node.value)}
          </Text>
        ) : (
          <ScalarInput node={node} onChange={onChange} />
        )}
        {onRemove && !readOnly && (
          <Tooltip label={t('configs.nbt.remove', {})}>
            <ActionIcon
              size='sm'
              variant='subtle'
              color='red'
              aria-label={t('configs.nbt.remove', {})}
              onClick={onRemove}
            >
              <FontAwesomeIcon icon={faTrash} />
            </ActionIcon>
          </Tooltip>
        )}
      </div>
      {container && open && (
        <>
          {children.map(([k, child], i) => (
            <NodeRow
              key={`${k}-${i}`}
              name={k}
              node={child}
              depth={depth + 1}
              onChange={(n) => setChild(i, n)}
              onRemove={() => removeChild(i)}
              readOnly={readOnly}
            />
          ))}
          {!readOnly && (
            <div style={{ paddingLeft: (depth + 1) * 16 + 24 }}>
              <AddRow
                list={node.type === 'list' ? node : null}
                onAdd={(key, n) => {
                  if (node.type === 'compound') {
                    const v = (node.value as [string, NbtNode][]).filter(([k]) => k !== key);
                    onChange({ type: 'compound', value: [...v, [key, n]] });
                  } else onChange({ type: 'list', value: [...(node.value as NbtNode[]), n] });
                }}
              />
            </div>
          )}
        </>
      )}
    </div>
  );
}

/** An NBT tree with typed values; containers open and close, entries can be added and removed. */
export default function NbtTree({
  root,
  onChange,
  readOnly = false,
}: {
  root: NbtNode;
  onChange: (n: NbtNode) => void;
  readOnly?: boolean;
}) {
  return (
    <div className='mcm-nbt'>
      <NodeRow name='(root)' node={root} depth={0} onChange={onChange} readOnly={readOnly} />
    </div>
  );
}
