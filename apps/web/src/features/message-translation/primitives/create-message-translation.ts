import { type Accessor, createMemo, createSignal } from 'solid-js';
import { createTranslation } from './create-translation';
import { createTranslationCapabilities } from './translation-capabilities';

type Message = {
  id: string;
  content: string;
};

/** The row owns one state shared by its normal body and timestamp props. */
export function createMessageTranslation(options: {
  message: Accessor<Message>;
  enabled: Accessor<boolean>;
  surface?: 'channel' | 'email';
  /** The part of a translated message the row renders, as it renders the original. */
  display?: (markdown: string) => string;
}) {
  const [translatedMarkdown, setTranslatedMarkdown] = createSignal<string>();
  const content = createMemo(() => options.message().content);
  const translation = createMemo(() => {
    if (!options.enabled()) return;
    const { capabilities, enabled } = createTranslationCapabilities();
    return createTranslation({
      ...capabilities,
      surface: options.surface ?? 'channel',
      format: 'markdown',
      content,
      enabled,
      message: () => ({
        type: options.surface ?? 'channel',
        id: options.message().id,
      }),
      detectionText: content,
      show: (markdown) =>
        setTranslatedMarkdown(
          markdown === undefined
            ? undefined
            : (options.display?.(markdown) ?? markdown)
        ),
    });
  });
  return {
    visible: () => translation()?.visible() ?? false,
    pending: () => translation()?.pending() ?? false,
    translated: () => translation()?.translated() ?? false,
    toggle: (event?: Event) =>
      translation()?.toggle(event) ?? Promise.resolve(),
    /** The server's translation of the stored Markdown, while shown. */
    translatedMarkdown,
  };
}

export type MessageTranslation = ReturnType<typeof createMessageTranslation>;
