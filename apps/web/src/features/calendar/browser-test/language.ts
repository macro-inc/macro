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
 * Every calendar and common message whose English the language words
 * differently, or hasn't translated: shown on a translated surface, each is
 * English the person can't read.
 */
function englishMessages(messages: Messages) {
  const english = new Set<string>();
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
      for (const form of forms)
        if (!form.includes('{{') && !kept.includes(form)) english.add(form);
    }
  }
  return english;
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
  const english = englishMessages(messages);
  await expect
    .poll(async () =>
      (await shownWords(scope)).filter(
        (word) => english.has(word) && !data.includes(word)
      )
    )
    .toEqual([]);
}
