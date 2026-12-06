import type { TranslationMessage } from '@service-cognition/generated/schemas/translationMessage';
import type { Result } from 'neverthrow';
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
/** Translations per block, unless the model found the content already in the target language. */
export type TranslationReply = {
  alreadyInTarget: boolean;
  translations: (string | null)[];
};
export type TranslateSegments = (
  message: TranslationMessage,
  blocks: string[],
  language: string,
  signal: AbortSignal
) => Promise<Result<TranslationReply, TranslationError>>;
