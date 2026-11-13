import { ResultAsync } from 'neverthrow';

const ISO_639_3: Readonly<Record<string, string>> = {
  en: 'eng',
  de: 'deu',
  fr: 'fra',
  es: 'spa',
  it: 'ita',
  nl: 'nld',
  pt: 'por',
  sv: 'swe',
  da: 'dan',
  nb: 'nob',
  fi: 'fin',
  pl: 'pol',
  ru: 'rus',
  ja: 'jpn',
  ko: 'kor',
  zh: 'cmn',
  hi: 'hin',
  id: 'ind',
  vi: 'vie',
  th: 'tha',
};

/** Keep uncertainty distinct so only a confident language mismatch offers translation. */
export async function detectSameLanguage(
  text: string,
  targetLanguage: string
): Promise<boolean | undefined> {
  const target = ISO_639_3[targetLanguage.split('-')[0]];
  if (!target || text.trim().length < 40) return undefined;
  // Full franc covers every interface language. Its ~117 KB gzip chunk loads
  // only inside the flag-gated message UI, never on the startup path.
  const detector = await ResultAsync.fromPromise(
    import('franc'),
    () => undefined
  );
  if (detector.isErr()) return undefined;
  const sample = text.slice(0, 2048);
  const languages = detector.value.francAll(sample, {
    minLength: 40,
  });
  const [best] = languages;
  if (!best || best[0] === 'und') return undefined;
  if (best[0] === target) return true;

  // We only need a mismatch, not an exact source language. Two close foreign
  // languages still need translation if neither is close to the viewer's language.
  const targetMatch = languages.find(([language]) => language === target);
  if (!targetMatch) return false;

  // Franc normalizes score gaps by character count. Preserve the short-text
  // threshold without treating clear long emails as increasingly uncertain.
  const lengthScale = Math.max(1, sample.length / 100);
  if ((best[1] - targetMatch[1]) * lengthScale < 0.05) return undefined;
  return false;
}
