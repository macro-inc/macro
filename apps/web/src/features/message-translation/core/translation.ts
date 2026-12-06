import type { TranslationMessage } from '@service-cognition/generated/schemas/translationMessage';
import { fromThrowable, type Result } from 'neverthrow';
import type { ExclusionCounts } from './translation-html';

export type { TranslationMessage };

/** A snapshot of one rendered message, never its persisted content. */
export type TranslationTarget = {
  /** Wire-format HTML of each leaf text block, in display order. */
  blocks: readonly string[];
  exclusions: ExclusionCounts;
  /** Replace each translated block; a null block keeps its original content. */
  apply: (translations: readonly (string | null)[]) => void;
  restore: () => void;
};
export type TranslationError = {
  kind: 'request' | 'invalid-response' | 'unavailable';
};
export type TranslateSegments = (
  message: TranslationMessage,
  blocks: string[],
  language: string,
  signal: AbortSignal
) => Promise<Result<(string | null)[], TranslationError>>;

const maximizedLocale = fromThrowable((tag: string) =>
  new Intl.Locale(tag).maximize()
);

/** Different language or script (`zh-Hans` vs `zh-Hant`); unknown or invalid sources never differ. */
export function isDifferentLanguage(
  source: string | null | undefined,
  viewer: string
): boolean {
  if (!source) return false;
  const from = maximizedLocale(source);
  const to = maximizedLocale(viewer);
  if (from.isErr() || to.isErr()) return false;
  return (
    from.value.language !== to.value.language ||
    from.value.script !== to.value.script
  );
}
