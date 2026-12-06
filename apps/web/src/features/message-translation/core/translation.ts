import type { TranslationMessage } from '@service-cognition/generated/schemas/translationMessage';
import type { Result } from 'neverthrow';
import type { ExclusionCounts, TranslationBlock } from './translation-html';

export type { TranslationMessage };

/** A snapshot of one rendered message, never its persisted content. */
export type TranslationTarget = {
  blocks: readonly TranslationBlock[];
  exclusions: ExclusionCounts;
  /** Apply independent blocks and return the count that kept their original content. */
  apply: (translations: readonly (string | null | undefined)[]) => number;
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
