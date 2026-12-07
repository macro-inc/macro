import type { Accessor } from 'solid-js';
import { createTranslation } from './create-translation';
import { emailDetectionText } from './language-detection';
import { createTranslationCapabilities } from './translation-capabilities';

/** The translated sanitized HTML goes to the existing email body renderer. */
export function createEmailTranslation(options: {
  html: Accessor<string>;
  messageId: Accessor<string | undefined>;
  enabled: Accessor<boolean>;
  onChange: (html: string | undefined) => void;
}) {
  const { capabilities, enabled } = createTranslationCapabilities();
  return createTranslation({
    ...capabilities,
    surface: 'email',
    format: 'html',
    content: options.html,
    enabled: () => enabled() && options.enabled(),
    message: () => {
      const id = options.messageId();
      return id ? { type: 'email', id } : undefined;
    },
    detectionText: () => emailDetectionText(options.html()),
    show: options.onChange,
  });
}
