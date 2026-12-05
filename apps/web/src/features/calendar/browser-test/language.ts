import { expect, type Locator } from '@playwright/test';
import de from '../../../lib/i18n/locales/de';
import en from '../../../lib/i18n/locales/en';
import ja from '../../../lib/i18n/locales/ja';

export const LANGUAGES = [
  { locale: 'de-DE', messages: de },
  { locale: 'ja-JP', messages: ja },
] as const;

type Messages = (typeof LANGUAGES)[number]['messages'];

/** The calendar and common messages, in the language where it has them. */
export function wordsIn(messages: Messages) {
  return {
    calendar: { ...en.calendar, ...messages.calendar },
    common: { ...en.common, ...messages.common },
  };
}

/**
 * How an end-time list writes a length of `minutes` in these words:
 * `1 Std. 15 Min.` in German.
 */
export function durationIn(
  words: ReturnType<typeof wordsIn>['calendar'],
  minutes: number
) {
  const count = (template: string, value: number) =>
    template.replace('{{count}}', String(value));
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  const restText = count(words.durationMinutes.other, rest);
  if (hours === 0) return restText;
  const hoursText = count(words.durationHours.other, hours);
  if (rest === 0) return hoursText;
  return words.durationHoursMinutes
    .replace('{{hours}}', hoursText)
    .replace('{{minutes}}', restText);
}

const PLACEHOLDER = /\{\{\s*\w+\s*\}\}/;

/**
 * The text a message with placeholders renders: its own words as written,
 * `{{count}}` a number and any other placeholder any short value. Undefined
 * for one without a word of three letters of its own ("{{start}} – {{end}}",
 * "{{day}}nd", "{{base}} in {{months}}"), which translated text matches too
 * ("Abwesend").
 */
function renderedPattern(template: string) {
  // Texts at even indexes, the placeholder names between them.
  const parts = template.split(/\{\{\s*(\w+)\s*\}\}/);
  const texts = parts.filter((_, index) => index % 2 === 0);
  if (!/\p{L}{3}/u.test(texts.join(' '))) return undefined;
  const pattern = parts
    .map((part, index) => {
      if (index % 2 === 0) return part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
      // A count is a number, so "{{count}}min" never matches "Termin", nor
      // "{{count}} min" written in another language.
      return part === 'count' ? '\\d(?:[\\d.,\\s]*\\d)?' : '.{1,80}?';
    })
    .join('');
  return new RegExp(`^${pattern}$`, 'u');
}

/**
 * Every calendar and common message whose English the language words
 * differently, or hasn't translated: shown on a translated surface, each is
 * English the person can't read. A message with placeholders is matched as
 * the text it renders.
 */
function englishMessages(messages: Messages) {
  const exact = new Set<string>();
  const rendered: RegExp[] = [];
  for (const namespace of ['calendar', 'common'] as const) {
    const translated: Record<string, unknown> = messages[namespace];
    for (const [key, source] of Object.entries(en[namespace])) {
      const forms: string[] =
        typeof source === 'string' ? [source] : Object.values(source);
      const translations = translated[key];
      const kept =
        typeof translations === 'object' && translations
          ? Object.values(translations)
          : [translations];
      for (const form of forms) {
        if (kept.includes(form)) continue;
        if (!PLACEHOLDER.test(form)) {
          exact.add(form);
          continue;
        }
        const pattern = renderedPattern(form);
        if (pattern) rendered.push(pattern);
      }
    }
  }
  return (word: string) =>
    exact.has(word) || rendered.some((pattern) => pattern.test(word));
}

/** The text and accessible labels a person meets inside `scope`. */
export function shownWords(scope: Locator) {
  return scope.evaluate((root) => {
    const words = new Set<string>();
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const text = node.textContent?.trim();
      if (text) words.add(text);
    }
    for (const element of [root, ...root.querySelectorAll('*')])
      for (const name of ['aria-label', 'placeholder', 'title']) {
        const value = element.getAttribute(name)?.trim();
        if (value) words.add(value);
      }
    return [...words];
  });
}

/**
 * Fails while `scope` shows any calendar or common message in English;
 * `data` lists the fixture's own words (titles, calendar names) that happen
 * to match one.
 */
export async function expectNoEnglish(
  scope: Locator,
  messages: Messages,
  data: readonly string[] = []
) {
  const isEnglish = englishMessages(messages);
  await expect
    .poll(async () =>
      (await shownWords(scope)).filter(
        (word) => isEnglish(word) && !data.includes(word)
      )
    )
    .toEqual([]);
}
