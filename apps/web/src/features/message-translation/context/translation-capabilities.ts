import type { Accessor } from 'solid-js';
import type { TranslateSegments, TranslationError } from '../core/translation';

/** Viewer and transport capabilities supplied by the application host. */
export type TranslationCapabilities = {
  language: Accessor<string>;
  scope: Accessor<string | undefined>;
  translate: TranslateSegments;
  onError: (error: TranslationError) => void;
  /** The model found the content already in the viewer's language. */
  onAlreadyInTarget: (language: string) => void;
};
