import type { Accessor } from 'solid-js';
import { createTranslation } from './create-translation';
import { htmlTranslationTarget } from './html-target';
import { createTranslationCapabilities } from './translation-capabilities';

export function createEmailTranslation(options: {
  html: Accessor<string>;
  messageId: Accessor<string | undefined>;
  sourceLanguage: Accessor<string | null | undefined>;
  enabled: Accessor<boolean>;
  onChange: (html: string | undefined) => void;
}) {
  const { capabilities, enabled } = createTranslationCapabilities();
  return createTranslation({
    ...capabilities,
    surface: 'email',
    target: () => undefined,
    content: options.html,
    enabled: () => enabled() && options.enabled(),
    message: () => {
      const id = options.messageId();
      return id ? { type: 'email', id } : undefined;
    },
    sourceLanguage: options.sourceLanguage,
    prepare: () => htmlTranslationTarget(options.html(), options.onChange),
  });
}
