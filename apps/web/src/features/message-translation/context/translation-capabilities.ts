import type { Accessor } from 'solid-js';
import type {
  DetectLanguage,
  TranslateSegments,
  TranslationError,
} from '../core/translation';

/** Viewer and transport capabilities supplied by the application host. */
export type TranslationCapabilities = {
  language: Accessor<string>;
  scope: Accessor<string | undefined>;
  translate: TranslateSegments;
  detectLanguage: DetectLanguage;
  onError: (error: TranslationError) => void;
};
