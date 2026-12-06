import {
  type Accessor,
  createMemo,
  createSignal,
  getOwner,
  runWithOwner,
} from 'solid-js';
import { createTranslation } from './create-translation';
import { createTranslationCapabilities } from './translation-capabilities';
import { prepareMessageTranslation } from './translation-editor';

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
  const owner = getOwner();
  const [translatedState, setTranslatedState] = createSignal<string>();
  const content = createMemo(() => options.message().content);
  const translation = createMemo(() => {
    if (!options.enabled()) return;
    const { capabilities, enabled } = createTranslationCapabilities();
    return createTranslation({
      ...capabilities,
      surface: options.surface ?? 'channel',
      target: () => undefined,
      content,
      enabled,
      message: () => ({
        type: options.surface ?? 'channel',
        id: options.message().id,
      }),
      sourceLanguage: () => options.message().detected_language,
      prepare: () =>
        runWithOwner(owner, () =>
          prepareMessageTranslation(content(), setTranslatedState)
        ),
    });
  });
  return {
    visible: () => translation()?.visible() ?? false,
    pending: () => translation()?.pending() ?? false,
    translated: () => translation()?.translated() ?? false,
    toggle: (event?: Event) =>
      translation()?.toggle(event) ?? Promise.resolve(),
    translatedState,
  };
}

export type MessageTranslation = ReturnType<typeof createMessageTranslation>;
