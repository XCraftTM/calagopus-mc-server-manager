import { Text, Textarea } from '@mantine/core';
import { useMemo } from 'react';
import TextInput from '@/elements/input/TextInput.tsx';
import { parseFormatted, type Style } from '../lib/format.ts';
import { useOverview } from '../lib/hooks.ts';
import { useExtTranslations } from '../translations.ts';
import McText from './McText.tsx';

/** MiniMessage is Paper's format (also Velocity and Paper forks); elsewhere only `&` codes are offered. */
export function useMiniMessage() {
  const { data } = useOverview();
  const info = data?.info;
  const software = `${info?.software ?? ''} ${info?.plugin?.software ?? ''} ${info?.plugin_platform ?? ''}`;
  return /paper|purpur|folia|leaf|pufferfish|gale|leaves|velocity/i.test(software);
}

/**
 * Text with `&`/`§` colour codes (and MiniMessage tags where supported), previewed in the game's
 * font. `multiline`: one line per row (lore, two-line MOTDs).
 */
export default function FormattedInput({
  label,
  description,
  placeholder,
  value,
  onChange,
  multiline = false,
  base,
  previewColor,
  maxLength = 1000,
  autoFocus,
}: {
  label?: string;
  description?: string;
  placeholder?: string;
  value: string;
  onChange: (v: string) => void;
  multiline?: boolean;
  base?: Style;
  previewColor?: string;
  maxLength?: number;
  autoFocus?: boolean;
}) {
  const { t } = useExtTranslations();
  const miniMessage = useMiniMessage();
  const preview = useMemo(
    () =>
      value
        ? parseFormatted(value, { miniMessage, base: { ...(previewColor ? { color: previewColor } : {}), ...base } })
        : null,
    [value, miniMessage, base, previewColor],
  );
  const hint = miniMessage ? t('format.hintMiniMessage', {}) : t('format.hint', {});
  return (
    <div className='mcm-formatted'>
      {multiline ? (
        <Textarea
          label={label}
          description={description}
          placeholder={placeholder}
          autosize
          minRows={2}
          maxRows={8}
          maxLength={maxLength}
          value={value}
          onChange={(e) => onChange(e.currentTarget.value)}
          data-autofocus={autoFocus || undefined}
        />
      ) : (
        <TextInput
          label={label}
          description={description}
          placeholder={placeholder}
          maxLength={maxLength}
          value={value}
          onChange={(e) => onChange(e.currentTarget.value)}
          data-autofocus={autoFocus || undefined}
        />
      )}
      {preview && (
        <div className='mcm-formatted-preview'>
          <McText component={preview} scale={2} />
        </div>
      )}
      <Text size='xs' c='dimmed' mt={4}>
        {hint}
      </Text>
    </div>
  );
}
