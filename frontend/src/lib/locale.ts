import { getTranslations } from '@/providers/TranslationProvider.tsx';

/** The panel's language (not the browser's), for dates, times and numbers. */
export function panelLocale(): string {
  try {
    return getTranslations().language || 'en';
  } catch {
    return 'en';
  }
}

/** Parses an ISO-8601 / PostgreSQL NaiveDateTime string as UTC milliseconds (`NaN` if unreadable). */
export function parseUtcMs(value: string | null | undefined): number {
  if (!value) return Number.NaN;
  return Date.parse(/[zZ]|[+-]\d\d:?\d\d$/.test(value) ? value : `${value}Z`);
}

function safeFormatDate(value: number | string | Date, format: (d: Date, locale: string) => string): string {
  const d = value instanceof Date ? value : new Date(value);
  if (Number.isNaN(d.getTime())) return '—';
  try {
    return format(d, panelLocale());
  } catch {
    return format(d, 'en');
  }
}

export const formatDateTime = (value: number | string | Date) => safeFormatDate(value, (d, l) => d.toLocaleString(l));

export const formatDate = (value: number | string | Date) => safeFormatDate(value, (d, l) => d.toLocaleDateString(l));

export const formatTime = (value: number | string | Date) =>
  safeFormatDate(value, (d, l) => d.toLocaleTimeString(l, { hour: '2-digit', minute: '2-digit' }));

export const formatNumber = (n: number) => {
  if (!Number.isFinite(n)) return '—';
  try {
    return n.toLocaleString(panelLocale());
  } catch {
    return n.toLocaleString('en');
  }
};
