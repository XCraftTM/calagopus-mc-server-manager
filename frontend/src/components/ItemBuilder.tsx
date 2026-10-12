import { faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { ColorInput, Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useEffect, useMemo, useState } from 'react';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Autocomplete from '@/elements/input/Autocomplete.tsx';
import NumberInput from '@/elements/input/NumberInput.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextArea from '@/elements/input/TextArea.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import { Modal, ModalFooter } from '@/elements/modals/Modal.tsx';
import { useServerStore } from '@/stores/server.ts';
import { api, qk } from '../lib/api.ts';
import { defaultMaxDamage, idPath, itemName, useGameLang } from '../lib/gameData.ts';
import { NAMED_COLORS } from '../lib/text.ts';
import type { EffectInstance, Enchant, ItemSpec, ItemView, TextComponent, TextComponentObject } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import ItemIcon from './ItemIcon.tsx';
import { tooltipLines } from './ItemTooltip.tsx';
import McText from './McText.tsx';

interface StyledLine {
  text: string;
  color: string;
  bold: boolean;
  italic: boolean;
  underlined: boolean;
  strikethrough: boolean;
}

const EMPTY_LINE: StyledLine = {
  text: '',
  color: '',
  bold: false,
  italic: false,
  underlined: false,
  strikethrough: false,
};

/** Simple single-segment components are editable in the form; anything else stays as raw JSON. */
function toLine(c: TextComponent | null | undefined): StyledLine | null {
  if (c === null || c === undefined) return null;
  if (typeof c === 'string') return { ...EMPTY_LINE, text: c };
  if (Array.isArray(c)) return null;
  const o = c as TextComponentObject;
  if (o.extra?.length || o.translate || typeof o.text !== 'string') return null;
  return {
    text: o.text,
    color: typeof o.color === 'string' ? o.color : '',
    bold: !!o.bold,
    italic: !!o.italic,
    underlined: !!o.underlined,
    strikethrough: !!o.strikethrough,
  };
}

function fromLine(l: StyledLine, defaultItalic: boolean): TextComponentObject {
  const c: TextComponentObject = { text: l.text };
  if (l.color) c.color = l.color;
  if (l.bold) c.bold = true;
  if (l.italic !== defaultItalic) c.italic = l.italic;
  if (l.underlined) c.underlined = true;
  if (l.strikethrough) c.strikethrough = true;
  return c;
}

export function specFromView(v: ItemView): ItemSpec {
  return {
    id: v.id,
    count: v.count,
    name: v.name,
    lore: v.lore,
    enchantments: v.enchantments,
    stored_enchantments: v.stored_enchantments,
    damage: v.damage,
    unbreakable: v.unbreakable,
    glint: v.glint,
    dyed_color: v.dyed_color,
    potion: v.potion,
    trim: v.trim,
    extra: v.extra,
    container: v.container?.map((c) => ({ slot: c.slot ?? 0, item: specFromView(c) })) ?? null,
  };
}

/** A view built from a spec, for the live preview. */
export function viewFromSpec(s: ItemSpec): ItemView {
  return {
    slot: null,
    id: s.id.includes(':') ? s.id : `minecraft:${s.id}`,
    count: s.count,
    name: s.name ?? null,
    item_name: null,
    lore: s.lore ?? [],
    enchantments: s.enchantments ?? [],
    stored_enchantments: s.stored_enchantments ?? [],
    damage: s.damage ?? null,
    max_damage: null,
    unbreakable: !!s.unbreakable,
    glint: s.glint ?? null,
    dyed_color: s.dyed_color ?? null,
    potion: s.potion ?? null,
    trim: s.trim ?? null,
    rarity: null,
    custom_model_data: null,
    attribute_modifiers: [],
    hide_tooltip: false,
    hidden_components: [],
    repair_cost: null,
    profile_name: null,
    profile_texture: null,
    container: s.container?.map((c) => ({ ...viewFromSpec(c.item), slot: c.slot })) ?? null,
    container_kind: null,
    extra: s.extra ?? {},
    raw: '',
  };
}

function langList(lang: Record<string, string> | null, prefix: string) {
  if (!lang) return [];
  return Object.keys(lang)
    .filter((k) => k.startsWith(prefix) && k.split('.').length === prefix.split('.').length + 1)
    .map((k) => ({ value: `minecraft:${k.slice(prefix.length)}`, label: lang[k] }))
    .sort((a, b) => a.label.localeCompare(b.label));
}

const COLOR_OPTIONS = Object.keys(NAMED_COLORS);

function LineEditor({
  value,
  onChange,
  onRemove,
  placeholder,
}: {
  value: StyledLine;
  onChange: (l: StyledLine) => void;
  onRemove?: () => void;
  placeholder: string;
}) {
  const { t } = useExtTranslations();
  const flags: (keyof StyledLine)[] = ['bold', 'italic', 'underlined', 'strikethrough'];
  return (
    <Group gap='xs' wrap='nowrap' align='flex-end'>
      <TextInput
        className='flex-1'
        placeholder={placeholder}
        value={value.text}
        onChange={(e) => onChange({ ...value, text: e.currentTarget.value })}
      />
      <Select
        className='w-36'
        placeholder={t('builder.color', {})}
        data={COLOR_OPTIONS.map((c) => ({ value: c, label: c.replace(/_/g, ' ') }))}
        value={COLOR_OPTIONS.includes(value.color) ? value.color : null}
        onChange={(c) => onChange({ ...value, color: c ?? '' })}
        clearable
      />
      <ColorInput
        className='w-32'
        placeholder='#RRGGBB'
        value={value.color.startsWith('#') ? value.color : ''}
        onChange={(c) => onChange({ ...value, color: c })}
      />
      <Group gap={2} wrap='nowrap'>
        {flags.map((f) => (
          <ActionIcon
            key={f}
            size='lg'
            variant={value[f] ? 'filled' : 'default'}
            aria-pressed={!!value[f]}
            title={t(`builder.format.${f as 'bold' | 'italic' | 'underlined' | 'strikethrough'}`, {})}
            onClick={() => onChange({ ...value, [f]: !value[f] })}
          >
            <span
              style={{
                fontWeight: f === 'bold' ? 700 : 400,
                fontStyle: f === 'italic' ? 'italic' : undefined,
                textDecoration: f === 'underlined' ? 'underline' : f === 'strikethrough' ? 'line-through' : undefined,
              }}
            >
              {f[0].toUpperCase()}
            </span>
          </ActionIcon>
        ))}
      </Group>
      {onRemove && (
        <ActionIcon color='red' variant='subtle' onClick={onRemove}>
          <FontAwesomeIcon icon={faTrash} />
        </ActionIcon>
      )}
    </Group>
  );
}

interface Props {
  opened: boolean;
  initial: ItemView | null;
  onClose: () => void;
  onSave: (spec: ItemSpec) => Promise<void> | void;
}

export default function ItemBuilder({ opened, initial, onClose, onSave }: Props) {
  const { t } = useExtTranslations();
  const server = useServerStore((s) => s.server.uuid);
  const lang = useGameLang();
  const [spec, setSpec] = useState<ItemSpec>({ id: 'minecraft:stone', count: 1 });
  const [nameLine, setNameLine] = useState<StyledLine | null>(null);
  const [loreLines, setLoreLines] = useState<StyledLine[] | null>(null);
  const [raw, setRaw] = useState('');
  const [mode, setMode] = useState<string>('basic');
  const [saving, setSaving] = useState(false);
  const [query, setQuery] = useState('');

  useEffect(() => {
    if (!opened) return;
    const s: ItemSpec = initial ? specFromView(initial) : { id: 'minecraft:stone', count: 1 };
    setSpec(s);
    setQuery(s.id);
    setNameLine(initial?.name ? toLine(initial.name) : { ...EMPTY_LINE });
    const lore = (initial?.lore ?? []).map(toLine);
    setLoreLines(lore.every(Boolean) ? (lore as StyledLine[]) : null);
    setRaw(initial?.raw ?? '');
    setMode('basic');
  }, [opened, initial]);

  const { data: ids } = useQuery({
    queryKey: qk(server, 'item-ids'),
    queryFn: () => api.itemIds(server),
    staleTime: Infinity,
    enabled: opened,
  });

  const idOptions = useMemo(() => {
    if (!ids) return [];
    const q = query.toLowerCase().replace(/^minecraft:/, '');
    return ids
      .map((id) => ({ id, label: itemName(lang, id) }))
      .filter((o) => !q || o.id.includes(q) || o.label.toLowerCase().includes(q))
      .slice(0, 60)
      .map((o) => ({ value: o.id, label: `${o.label} (${idPath(o.id)})` }));
  }, [ids, query, lang]);

  const enchantOptions = useMemo(() => langList(lang, 'enchantment.minecraft.'), [lang]);
  const effectOptions = useMemo(() => langList(lang, 'effect.minecraft.'), [lang]);
  const potionOptions = useMemo(
    () =>
      lang
        ? Object.keys(lang)
            .filter((k) => k.startsWith('item.minecraft.potion.effect.'))
            .map((k) => k.slice('item.minecraft.potion.effect.'.length))
            .flatMap((p) => [
              p,
              ...(['empty', 'water', 'mundane', 'thick', 'awkward'].includes(p) ? [] : [`long_${p}`, `strong_${p}`]),
            ])
            .map((p) => ({ value: `minecraft:${p}`, label: p.replace(/_/g, ' ') }))
        : [],
    [lang],
  );
  const trimMaterials = useMemo(() => langList(lang, 'trim_material.minecraft.'), [lang]);
  const trimPatterns = useMemo(() => langList(lang, 'trim_pattern.minecraft.'), [lang]);

  const finalSpec: ItemSpec = useMemo(() => {
    if (mode === 'raw' && raw.trim()) return { id: spec.id, count: spec.count, raw: raw.trim() };
    const out: ItemSpec = { ...spec, raw: null };
    if (nameLine) out.name = nameLine.text ? fromLine(nameLine, true) : null;
    if (loreLines) out.lore = loreLines.filter((l) => l.text).map((l) => fromLine(l, true));
    return out;
  }, [spec, nameLine, loreLines, raw, mode]);

  const preview = useMemo(() => viewFromSpec(finalSpec), [finalSpec]);
  const tooltip = useMemo(() => {
    const rows = tooltipLines(preview, lang);
    return rows.flatMap((r, i) => (i === 0 ? r : [{ text: '\n' }, ...r]));
  }, [preview, lang]);

  const isBook = idPath(spec.id) === 'enchanted_book';
  const enchantKey = isBook ? 'stored_enchantments' : 'enchantments';
  const enchants: Enchant[] = (spec[enchantKey] as Enchant[] | undefined) ?? [];
  const setEnchants = (e: Enchant[]) => setSpec({ ...spec, [enchantKey]: e });
  const maxDamage = defaultMaxDamage(spec.id);
  const isDyeable = /leather_|wolf_armor/.test(spec.id);
  const isPotion = /potion|tipped_arrow/.test(spec.id);
  const isArmor = /_(helmet|chestplate|leggings|boots)$/.test(spec.id);
  const effects: EffectInstance[] = spec.potion?.effects ?? [];
  const setPotion = (p: Partial<NonNullable<ItemSpec['potion']>>) =>
    setSpec({ ...spec, potion: { potion: null, custom_color: null, effects: [], ...(spec.potion ?? {}), ...p } });

  const save = async () => {
    setSaving(true);
    try {
      await onSave(finalSpec);
      onClose();
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={initial ? t('builder.editTitle', {}) : t('builder.createTitle', {})}
      size='xl'
    >
      <div className='mcm-builder'>
        <div className='mcm-builder-preview'>
          <ItemIcon item={preview} size={64} />
          <div className='mcm-tooltip mcm-tooltip-static'>
            <McText segments={tooltip} scale={2} firstLineGap={2} />
          </div>
        </div>

        <Tabs value={mode} onChange={(v) => setMode(v ?? 'basic')}>
          <Tabs.List>
            <Tabs.Tab value='basic'>{t('builder.tabs.basic', {})}</Tabs.Tab>
            <Tabs.Tab value='enchantments'>{t('builder.tabs.enchantments', {})}</Tabs.Tab>
            <Tabs.Tab value='properties'>{t('builder.tabs.properties', {})}</Tabs.Tab>
            <Tabs.Tab value='components'>{t('builder.tabs.components', {})}</Tabs.Tab>
            <Tabs.Tab value='raw'>{t('builder.tabs.raw', {})}</Tabs.Tab>
          </Tabs.List>

          <Tabs.Panel value='basic' pt='md'>
            <Stack>
              <Group grow align='flex-end'>
                <Autocomplete
                  label={t('builder.item', {})}
                  value={query}
                  onChange={(v) => {
                    setQuery(v);
                    if (ids?.includes(v)) setSpec({ ...spec, id: v });
                  }}
                  onOptionSubmit={(v) => setSpec({ ...spec, id: v })}
                  data={idOptions}
                  limit={60}
                  renderOption={({ option }) => (
                    <Group gap='xs' wrap='nowrap'>
                      <ItemIcon item={viewFromSpec({ id: option.value, count: 1 })} size={24} />
                      <span>{`${itemName(lang, option.value)} (${idPath(option.value)})`}</span>
                    </Group>
                  )}
                />
                <NumberInput
                  label={t('builder.count', {})}
                  min={1}
                  max={99}
                  value={spec.count}
                  onChange={(v) => setSpec({ ...spec, count: Number(v) || 1 })}
                />
              </Group>
              <div>
                <Text size='sm' fw={500} mb={4}>
                  {t('builder.name', {})}
                </Text>
                {nameLine ? (
                  <LineEditor value={nameLine} onChange={setNameLine} placeholder={itemName(lang, spec.id)} />
                ) : (
                  <Text size='sm' c='dimmed'>
                    {t('builder.complexText', {})}
                  </Text>
                )}
              </div>
              <div>
                <Group justify='space-between' mb={4}>
                  <Text size='sm' fw={500}>
                    {t('builder.lore', {})}
                  </Text>
                  {loreLines && (
                    <Button
                      size='compact-xs'
                      variant='subtle'
                      leftSection={<FontAwesomeIcon icon={faPlus} />}
                      onClick={() => setLoreLines([...loreLines, { ...EMPTY_LINE }])}
                    >
                      {t('builder.addLine', {})}
                    </Button>
                  )}
                </Group>
                {loreLines ? (
                  <Stack gap='xs'>
                    {loreLines.map((l, i) => (
                      <LineEditor
                        key={i}
                        value={l}
                        placeholder={t('builder.loreLine', {})}
                        onChange={(n) => setLoreLines(loreLines.map((x, j) => (j === i ? n : x)))}
                        onRemove={() => setLoreLines(loreLines.filter((_, j) => j !== i))}
                      />
                    ))}
                  </Stack>
                ) : (
                  <Text size='sm' c='dimmed'>
                    {t('builder.complexText', {})}
                  </Text>
                )}
              </div>
            </Stack>
          </Tabs.Panel>

          <Tabs.Panel value='enchantments' pt='md'>
            <Stack gap='xs'>
              {enchants.map((e, i) => (
                <Group key={i} gap='xs' wrap='nowrap'>
                  <Select
                    className='flex-1'
                    searchable
                    data={enchantOptions}
                    value={e.id}
                    onChange={(v) => v && setEnchants(enchants.map((x, j) => (j === i ? { ...x, id: v } : x)))}
                  />
                  <NumberInput
                    className='w-28'
                    min={1}
                    max={255}
                    value={e.level}
                    onChange={(v) =>
                      setEnchants(enchants.map((x, j) => (j === i ? { ...x, level: Number(v) || 1 } : x)))
                    }
                  />
                  <ActionIcon
                    color='red'
                    variant='subtle'
                    onClick={() => setEnchants(enchants.filter((_, j) => j !== i))}
                  >
                    <FontAwesomeIcon icon={faTrash} />
                  </ActionIcon>
                </Group>
              ))}
              <Button
                variant='light'
                className='w-fit!'
                leftSection={<FontAwesomeIcon icon={faPlus} />}
                onClick={() =>
                  setEnchants([...enchants, { id: enchantOptions[0]?.value ?? 'minecraft:sharpness', level: 1 }])
                }
              >
                {t('builder.addEnchantment', {})}
              </Button>
              <SegmentedControl
                className='w-fit'
                data={[
                  { value: 'default', label: t('builder.glintDefault', {}) },
                  { value: 'on', label: t('builder.glintOn', {}) },
                  { value: 'off', label: t('builder.glintOff', {}) },
                ]}
                value={spec.glint === true ? 'on' : spec.glint === false ? 'off' : 'default'}
                onChange={(v) => setSpec({ ...spec, glint: v === 'on' ? true : v === 'off' ? false : null })}
              />
            </Stack>
          </Tabs.Panel>

          <Tabs.Panel value='properties' pt='md'>
            <Stack>
              <Group grow align='flex-end'>
                <NumberInput
                  label={maxDamage ? t('builder.damageOf', { max: String(maxDamage) }) : t('builder.damage', {})}
                  min={0}
                  max={maxDamage ?? 100000}
                  value={spec.damage ?? 0}
                  onChange={(v) => setSpec({ ...spec, damage: Number(v) || null })}
                />
                <Switch
                  label={t('builder.unbreakable', {})}
                  checked={!!spec.unbreakable}
                  onChange={(e) => setSpec({ ...spec, unbreakable: e.currentTarget.checked })}
                />
              </Group>
              {isDyeable && (
                <ColorInput
                  label={t('builder.dye', {})}
                  value={
                    spec.dyed_color !== null && spec.dyed_color !== undefined
                      ? `#${spec.dyed_color.toString(16).padStart(6, '0')}`
                      : ''
                  }
                  onChange={(c) => setSpec({ ...spec, dyed_color: c ? parseInt(c.slice(1), 16) : null })}
                />
              )}
              {isPotion && (
                <Stack gap='xs'>
                  <Group grow>
                    <Select
                      label={t('builder.potion', {})}
                      searchable
                      clearable
                      data={potionOptions}
                      value={spec.potion?.potion ?? null}
                      onChange={(v) => setPotion({ potion: v })}
                    />
                    <ColorInput
                      label={t('builder.potionColor', {})}
                      value={
                        spec.potion?.custom_color !== null && spec.potion?.custom_color !== undefined
                          ? `#${spec.potion.custom_color.toString(16).padStart(6, '0')}`
                          : ''
                      }
                      onChange={(c) => setPotion({ custom_color: c ? parseInt(c.slice(1), 16) : null })}
                    />
                  </Group>
                  {effects.map((e, i) => (
                    <Group key={i} gap='xs' wrap='nowrap'>
                      <Select
                        className='flex-1'
                        searchable
                        data={effectOptions}
                        value={e.id}
                        onChange={(v) =>
                          v && setPotion({ effects: effects.map((x, j) => (j === i ? { ...x, id: v } : x)) })
                        }
                      />
                      <NumberInput
                        className='w-24'
                        label={t('builder.level', {})}
                        min={1}
                        max={256}
                        value={e.amplifier + 1}
                        onChange={(v) =>
                          setPotion({
                            effects: effects.map((x, j) => (j === i ? { ...x, amplifier: (Number(v) || 1) - 1 } : x)),
                          })
                        }
                      />
                      <NumberInput
                        className='w-28'
                        label={t('builder.seconds', {})}
                        min={1}
                        value={Math.round(e.duration / 20)}
                        onChange={(v) =>
                          setPotion({
                            effects: effects.map((x, j) => (j === i ? { ...x, duration: (Number(v) || 1) * 20 } : x)),
                          })
                        }
                      />
                      <ActionIcon
                        color='red'
                        variant='subtle'
                        onClick={() => setPotion({ effects: effects.filter((_, j) => j !== i) })}
                      >
                        <FontAwesomeIcon icon={faTrash} />
                      </ActionIcon>
                    </Group>
                  ))}
                  <Button
                    variant='light'
                    className='w-fit!'
                    leftSection={<FontAwesomeIcon icon={faPlus} />}
                    onClick={() =>
                      setPotion({
                        effects: [
                          ...effects,
                          {
                            id: 'minecraft:speed',
                            amplifier: 0,
                            duration: 3600,
                            show_particles: true,
                            show_icon: true,
                          },
                        ],
                      })
                    }
                  >
                    {t('builder.addEffect', {})}
                  </Button>
                </Stack>
              )}
              {isArmor && (
                <Group grow>
                  <Select
                    label={t('builder.trimMaterial', {})}
                    clearable
                    data={trimMaterials}
                    value={spec.trim?.material ?? null}
                    onChange={(v) =>
                      setSpec({
                        ...spec,
                        trim: v
                          ? { material: v, pattern: spec.trim?.pattern ?? trimPatterns[0]?.value ?? 'minecraft:sentry' }
                          : null,
                      })
                    }
                  />
                  <Select
                    label={t('builder.trimPattern', {})}
                    data={trimPatterns}
                    disabled={!spec.trim}
                    value={spec.trim?.pattern ?? null}
                    onChange={(v) => v && spec.trim && setSpec({ ...spec, trim: { ...spec.trim, pattern: v } })}
                  />
                </Group>
              )}
            </Stack>
          </Tabs.Panel>

          <Tabs.Panel value='components' pt='md'>
            <Stack gap='xs'>
              <Text size='sm' c='dimmed'>
                {t('builder.componentsHelp', {})}
              </Text>
              {Object.entries(spec.extra ?? {}).map(([k, v]) => (
                <Group key={k} gap='xs' wrap='nowrap' align='flex-start'>
                  <TextInput className='w-64' value={k} readOnly />
                  <TextArea
                    className='flex-1'
                    autosize
                    minRows={1}
                    maxRows={6}
                    value={v}
                    styles={{ input: { fontFamily: 'monospace' } }}
                    onChange={(e) => setSpec({ ...spec, extra: { ...spec.extra, [k]: e.currentTarget.value } })}
                  />
                  <ActionIcon
                    color='red'
                    variant='subtle'
                    onClick={() => {
                      const next = { ...spec.extra };
                      delete next[k];
                      setSpec({ ...spec, extra: next });
                    }}
                  >
                    <FontAwesomeIcon icon={faTrash} />
                  </ActionIcon>
                </Group>
              ))}
              <NewComponent onAdd={(k, v) => setSpec({ ...spec, extra: { ...(spec.extra ?? {}), [k]: v } })} />
            </Stack>
          </Tabs.Panel>

          <Tabs.Panel value='raw' pt='md'>
            <Stack gap='xs'>
              <Text size='sm' c='dimmed'>
                {t('builder.rawHelp', {})}
              </Text>
              <TextArea
                autosize
                minRows={6}
                maxRows={20}
                value={raw}
                onChange={(e) => setRaw(e.currentTarget.value)}
                styles={{ input: { fontFamily: 'monospace', fontSize: 12 } }}
              />
            </Stack>
          </Tabs.Panel>
        </Tabs>
      </div>
      <ModalFooter>
        <Button variant='default' onClick={onClose}>
          {t('common.cancel', {})}
        </Button>
        <Button loading={saving} onClick={save} disabled={!finalSpec.id}>
          {t('common.save', {})}
        </Button>
      </ModalFooter>
    </Modal>
  );
}

function NewComponent({ onAdd }: { onAdd: (key: string, value: string) => void }) {
  const { t } = useExtTranslations();
  const [key, setKey] = useState('');
  const [value, setValue] = useState('');
  return (
    <Group gap='xs' wrap='nowrap' align='flex-end'>
      <TextInput
        className='w-64'
        label={t('builder.componentKey', {})}
        placeholder='minecraft:custom_data'
        value={key}
        onChange={(e) => setKey(e.currentTarget.value)}
      />
      <TextInput
        className='flex-1'
        label={t('builder.componentValue', {})}
        placeholder='{key:1b}'
        value={value}
        onChange={(e) => setValue(e.currentTarget.value)}
        styles={{ input: { fontFamily: 'monospace' } }}
      />
      <Button
        variant='light'
        disabled={!key || !value}
        onClick={() => {
          onAdd(key.includes(':') ? key : `minecraft:${key}`, value);
          setKey('');
          setValue('');
        }}
      >
        {t('builder.addComponent', {})}
      </Button>
    </Group>
  );
}
