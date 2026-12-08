import { type Accessor, createSignal } from 'solid-js';
import type { Translation, TranslationSource } from '../core/translation';
import { createTranslation } from './create-translation';
import { createTranslationCapabilities } from './translation-capabilities';

/**
 * One scope's translation. The translated content lives only in this signal;
 * the source it was made from is never changed.
 */
export function createScopeTranslation(
  source: Accessor<TranslationSource | undefined>,
  host = createTranslationCapabilities()
): Translation {
  const [content, setContent] = createSignal<string>();
  const translation = createTranslation({
    ...host.capabilities,
    enabled: host.enabled,
    source,
    show: setContent,
  });
  return { ...translation, content };
}
