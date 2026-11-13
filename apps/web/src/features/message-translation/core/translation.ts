import type { Result } from 'neverthrow';

/** A snapshot of the text currently rendered by one message body. */
export type TranslationTarget = {
  segments: readonly string[];
  /** Applies a partial batch without changing markup, attributes, or resources. */
  apply: (translations: readonly (string | undefined)[]) => void;
  restore: () => void;
};

export type TranslationError = {
  kind: 'request' | 'invalid-response' | 'unavailable';
};

/** Transport is injected so the controller never depends on an app client. */
export type TranslateSegments = (
  segments: string[],
  language: string,
  signal: AbortSignal
) => Promise<Result<string[], TranslationError>>;

/** True means same language; false means another language; undefined is uncertain. */
export type DetectLanguage = (
  text: string,
  targetLanguage: string
) => Promise<boolean | undefined>;
