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

/** False includes uncertainty. The detector never hides a short or ambiguous message. */
export async function detectSameLanguage(
  text: string,
  targetLanguage: string
): Promise<boolean> {
  if (text.trim().length < 40) return false;
  // Full franc covers every interface language. Its ~117 KB gzip chunk loads
  // only inside the flag-gated message UI, never on the startup path.
  const detector = await ResultAsync.fromPromise(
    import('franc'),
    () => undefined
  );
  if (detector.isErr()) return false;
  const [best, next] = detector.value.francAll(text.slice(0, 2048), {
    minLength: 40,
  });
  if (!best || best[0] === 'und') return false;
  if (next && best[1] - next[1] < 0.05) return false;
  return best[0] === ISO_639_3[targetLanguage.split('-')[0]];
}
