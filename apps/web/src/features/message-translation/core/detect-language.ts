import { fromThrowable } from 'neverthrow';

/** The part of an `eld` instance detection uses. */
export type LanguageDetector = {
  detect: (text: string) => { language: string; isReliable: () => boolean };
};

/** Why the Translate action is or is not offered, recorded on translation spans. */
export type OfferReason =
  | 'different-language'
  | 'same-language'
  | 'related-language'
  | 'undetected';

const MIN_LETTERS = 10;
const LETTER = /\p{L}/gu;
/** Readers of one language read the others well enough that an offer is noise. */
const RELATED_LANGUAGES = [
  ['da', 'no', 'nb', 'nn'],
  ['hr', 'sr', 'bs', 'sl'],
  ['cs', 'sk'],
  ['ms', 'id'],
];
// Code, mentions, citations, link targets and URLs carry no prose language.
const NON_PROSE = [
  // Quoted history and plain-text signatures are someone else's language.
  /^-- ?$[\s\S]*/m,
  /^\s*>.*$/gm,
  /```[\s\S]*?```/g,
  /`[^`\n]*`/g,
  /<(m-[a-z-]+)\b[^>]*>[\s\S]*?<\/\1>/g,
  /\[\[[^\]]*\]\]/g,
  /\]\([^)]*\)/g,
  /\b(?:https?:\/\/|www\.)\S+/g,
  /\S+@\S+\.\S+/g,
];

/** Plain prose for detection from Markdown or text extracted from an email. */
export function proseForDetection(text: string): string {
  return NON_PROSE.reduce(
    (prose, pattern) => prose.replace(pattern, ' '),
    text
  );
}

/** An ISO 639-1 code, or undefined for short or unreliable text. */
export function detectLanguage(
  detector: LanguageDetector,
  text: string
): string | undefined {
  const prose = proseForDetection(text);
  if ((prose.match(LETTER)?.length ?? 0) < MIN_LETTERS) return;
  const result = detector.detect(prose);
  if (!result.language || !result.isReliable()) return;
  return result.language;
}

const maximizedLocale = fromThrowable((tag: string) =>
  new Intl.Locale(tag).maximize()
);

function related(a: string, b: string) {
  return RELATED_LANGUAGES.some(
    (group) => group.includes(a) && group.includes(b)
  );
}

export function offerReason(
  detected: string | undefined,
  viewer: string
): OfferReason {
  if (!detected) return 'undetected';
  const from = maximizedLocale(detected);
  const to = maximizedLocale(viewer);
  if (from.isErr() || to.isErr()) return 'undetected';
  // eld reports bare language codes, so a script differs only when detection
  // names one; otherwise `zh` would always look like Simplified Chinese.
  const sameLanguage = from.value.language === to.value.language;
  const scriptKnown = new Intl.Locale(detected).script !== undefined;
  if (sameLanguage && scriptKnown && from.value.script !== to.value.script)
    return 'different-language';
  if (sameLanguage) return 'same-language';
  if (related(from.value.language, to.value.language))
    return 'related-language';
  return 'different-language';
}

/** Offer when the detected language, or its script (`zh-Hans` vs `zh-Hant`), differs from the viewer's. */
export function shouldOfferTranslation(
  detected: string | undefined,
  viewer: string
): boolean {
  return offerReason(detected, viewer) === 'different-language';
}
