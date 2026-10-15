import { faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { ColorInput, Text } from '@mantine/core';
import { useEffect, useMemo, useRef, useState } from 'react';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextArea from '@/elements/input/TextArea.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { useKeyboardShortcut } from '@/plugins/quick-actions/useKeyboardShortcuts.ts';
import { isSimpleComponent, parseFormatted, toLegacyCodes } from '../lib/format.ts';
import { defaultMaxDamage, idPath, itemName, useGameLang } from '../lib/gameData.ts';
import type { EffectInstance, Enchant, ItemSpec, ItemView } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import FormattedInput, { useMiniMessage } from './FormattedInput.tsx';
import FormFooter from './FormFooter.tsx';
import ItemIcon from './ItemIcon.tsx';
import ItemPicker from './ItemPicker.tsx';
import { tooltipLines } from './ItemTooltip.tsx';
import McText from './McText.tsx';
import NumberInput from './NumberField.tsx';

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
  return (
    Object.keys(lang)
      // `enchantment.minecraft.sharpness`, not `enchantment.minecraft.sharpness.desc`
      .filter((k) => k.startsWith(prefix) && !k.slice(prefix.length).includes('.'))
      .map((k) => ({ value: `minecraft:${k.slice(prefix.length)}`, label: lang[k] }))
      .sort((a, b) => a.label.localeCompare(b.label))
  );
}

/** Entries of every namespace (`enchantment.<ns>.<name>`): vanilla, datapacks, plugins and mods. */
function langListAll(lang: Record<string, string> | null, kind: string) {
  if (!lang) return [];
  const re = new RegExp(`^${kind}\\.([a-z0-9_-]+)\\.([a-z0-9_/-]+)$`);
  const out: { value: string; label: string }[] = [];
  for (const k of Object.keys(lang)) {
    const m = re.exec(k);
    // `enchantment.level.5` is the numeral "V", not an enchantment of a `level` namespace
    if (!m || m[1] === 'level') continue;
    out.push({ value: `${m[1]}:${m[2]}`, label: m[1] === 'minecraft' ? lang[k] : `${lang[k]} (${m[1]})` });
  }
  return out.sort((a, b) => a.label.localeCompare(b.label));
}

interface Props {
  opened: boolean;
  initial: ItemView | null;
  onClose: () => void;
  onSave: (spec: ItemSpec) => Promise<void> | void;
}

export default function ItemBuilder({ opened, initial, onClose, onSave }: Props) {
  const { t } = useExtTranslations();
  const lang = useGameLang();
  const [spec, setSpec] = useState<ItemSpec>({ id: 'minecraft:stone', count: 1 });
  // `&` codes / MiniMessage; null when the existing text is more than styled text (kept as is)
  const [nameText, setNameText] = useState<string | null>(null);
  const [loreText, setLoreText] = useState<string | null>(null);
  const miniMessage = useMiniMessage();
  const [raw, setRaw] = useState('');
  const [mode, setMode] = useState<string>('basic');
  const [saving, setSaving] = useState(false);
  const [picking, setPicking] = useState(false);

  useEffect(() => {
    if (!opened) return;
    const s: ItemSpec = initial ? specFromView(initial) : { id: 'minecraft:stone', count: 1 };
    setSpec(s);
    setNameText(!initial?.name ? '' : isSimpleComponent(initial.name) ? toLegacyCodes(initial.name) : null);
    const lore = initial?.lore ?? [];
    setLoreText(lore.every(isSimpleComponent) ? lore.map((l) => toLegacyCodes(l)).join('\n') : null);
    setRaw(initial?.raw ?? '');
    setMode('basic');
  }, [opened, initial]);

  const enchantOptions = useMemo(() => langListAll(lang, 'enchantment'), [lang]);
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
    // custom names and lore are italic in the game unless told otherwise
    const parse = (text: string) => parseFormatted(text, { miniMessage, base: { italic: false } });
    if (nameText !== null) out.name = nameText.trim() ? parse(nameText) : null;
    if (loreText !== null)
      out.lore = loreText
        .split('\n')
        .filter((l) => l.trim())
        .map(parse);
    return out;
  }, [spec, nameText, loreText, raw, mode, miniMessage]);

  // the edited item keeps what its model depends on (custom model data, components), with the new damage
  const preview = useMemo(() => {
    const view = viewFromSpec(finalSpec);
    const state = initial && initial.id === view.id ? initial.model_state : null;
    return state ? { ...view, model_state: { ...state, damage: finalSpec.damage ?? undefined } } : view;
  }, [finalSpec, initial]);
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
  const saveRef = useRef(save);
  saveRef.current = save;
  // Ctrl+S like the rest of the panel
  useKeyboardShortcut('s', () => void saveRef.current(), { id: 'general.save', enabled: opened && !saving });

  return (
    <>
      <Modal
        className='mcm-root'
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
                  <div>
                    <Text size='sm' fw={500} mb={4}>
                      {t('builder.item', {})}
                    </Text>
                    <button type='button' className='mcm-item-field' onClick={() => setPicking(true)}>
                      <ItemIcon item={viewFromSpec({ id: spec.id, count: 1 })} size={24} />
                      <span className='min-w-0'>
                        <span className='mcm-item-field-name'>{itemName(lang, spec.id)}</span>
                        <span className='mcm-item-field-id'>{spec.id}</span>
                      </span>
                    </button>
                  </div>
                  <NumberInput
                    label={t('builder.count', {})}
                    min={1}
                    max={99}
                    value={spec.count}
                    onChange={(v) => setSpec({ ...spec, count: Number(v) || 1 })}
                  />
                </Group>
                {nameText !== null ? (
                  <FormattedInput
                    label={t('builder.name', {})}
                    placeholder={itemName(lang, spec.id)}
                    value={nameText}
                    onChange={setNameText}
                    maxLength={256}
                  />
                ) : (
                  <Text size='sm' c='dimmed'>
                    {`${t('builder.name', {})}: ${t('builder.complexText', {})}`}
                  </Text>
                )}
                {loreText !== null ? (
                  <FormattedInput
                    label={t('builder.lore', {})}
                    description={t('builder.loreHelp', {})}
                    placeholder={t('builder.loreLine', {})}
                    value={loreText}
                    onChange={setLoreText}
                    multiline
                    previewColor='dark_purple'
                    maxLength={4000}
                  />
                ) : (
                  <Text size='sm' c='dimmed'>
                    {`${t('builder.lore', {})}: ${t('builder.complexText', {})}`}
                  </Text>
                )}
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
                            ? {
                                material: v,
                                pattern: spec.trim?.pattern ?? trimPatterns[0]?.value ?? 'minecraft:sentry',
                              }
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
        <FormFooter>
          <Button loading={saving} onClick={save} disabled={!finalSpec.id}>
            {t('common.save', {})}
          </Button>
          <Button variant='default' onClick={onClose}>
            {t('common.cancel', {})}
          </Button>
        </FormFooter>
      </Modal>
      <ItemPicker
        opened={picking}
        value={spec.id}
        onClose={() => setPicking(false)}
        onPick={(id) => setSpec({ ...spec, id })}
      />
    </>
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
