import { getTranslations } from '@/providers/TranslationProvider.tsx';

/** The panel's language (not the browser's), for dates, times and numbers. */
export function panelLocale(): string {
  try {
    return getTranslations().language || 'en';
  } catch {
    return 'en';
  }
}

export const formatDateTime = (value: number | string | Date) => new Date(value).toLocaleString(panelLocale());

export const formatDate = (value: number | string | Date) => new Date(value).toLocaleDateString(panelLocale());

export const formatTime = (value: number | string | Date) =>
  new Date(value).toLocaleTimeString(panelLocale(), { hour: '2-digit', minute: '2-digit' });

export const formatNumber = (n: number) => n.toLocaleString(panelLocale());
