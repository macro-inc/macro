import { type Accessor, createMemo, createSignal } from 'solid-js';
import { createTranslation } from './create-translation';
import { createTranslationCapabilities } from './translation-capabilities';
import { messageTranslationTarget } from './translation-editor';

type Message = {
  id: string;
  content: string;
  detected_language?: string | null;
};

/** The row owns one state shared by its normal body and timestamp props. */
export function createMessageTranslation(options: {
  message: Accessor<Message>;
  enabled: Accessor<boolean>;
  surface?: 'channel' | 'email';
}) {
  const { capabilities, enabled } = createTranslationCapabilities();
  const [translatedState, setTranslatedState] = createSignal<string>();
  const content = createMemo(() => options.message().content);
  const translation = createTranslation({
    ...capabilities,
    surface: options.surface ?? 'channel',
    target: () => undefined,
    content,
    enabled: () => enabled() && options.enabled(),
    message: () => ({
      type: options.surface ?? 'channel',
      id: options.message().id,
    }),
    sourceLanguage: () => options.message().detected_language,
    prepare: () => messageTranslationTarget(content(), setTranslatedState),
  });
  return { ...translation, translatedState };
}

export type MessageTranslation = ReturnType<typeof createMessageTranslation>;
