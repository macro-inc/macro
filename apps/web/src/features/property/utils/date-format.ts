import { formatLocale } from '@app/lib/i18n';

const formats = new Map<string, Intl.DateTimeFormat>();

/**
 * A date formatter in the interface language's locale, built once per locale
 * and `name`: a table of a thousand dates would otherwise build a thousand.
 */
export function localeDateFormat(
  name: string,
  options: Intl.DateTimeFormatOptions,
  locale: string = formatLocale()
): Intl.DateTimeFormat {
  const key = `${locale}|${name}`;
  let format = formats.get(key);
  if (!format) {
    format = new Intl.DateTimeFormat(locale, options);
    formats.set(key, format);
  }
  return format;
}
