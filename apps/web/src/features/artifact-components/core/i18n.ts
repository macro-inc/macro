/**
 * `@app/lib/i18n` for the artifact components bundle (the build resolves the
 * app's module here): English only, read from the app's own dictionary, so
 * the bundle carries one language instead of loaders for all of them. Labels a
 * page sets through attributes are the page's own language.
 */
import {
  formatMessage,
  lookupMessage,
  type PluralKey,
  pluralForm,
  type TranslationKey,
  type TranslationParams,
} from '@app/lib/i18n/dictionary';
import { DEFAULT_LANGUAGE } from '@app/lib/i18n/languages';
import en from '@app/lib/i18n/locales/en';

type MessageParams<K extends TranslationKey> = K extends PluralKey
  ? [params: TranslationParams & { count: number }]
  : [params?: TranslationParams];

/** The page's language for dates and numbers. */
export function formatLocale(): string {
  return navigator.language || DEFAULT_LANGUAGE;
}

export function t<K extends TranslationKey>(
  key: K,
  ...[params]: MessageParams<K>
): string {
  const message = lookupMessage(en, key) ?? key;
  const template =
    typeof message === 'string'
      ? message
      : pluralForm(message, Number(params?.count ?? 0), DEFAULT_LANGUAGE);
  return formatMessage(template, params, formatLocale());
}
