import type { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import type { Accessor, ComponentProps } from 'solid-js';
import { createMessageTranslation } from './primitives/create-message-translation';
import { TranslatedMessageBody, TranslationControl } from './views/translation';

export {
  createMessageTranslation,
  type MessageTranslation,
} from './primitives/create-message-translation';
export {
  MessageTranslationAction,
  TranslatedMessageBody,
  TranslationControl,
} from './views/translation';

type MarkdownProps = ComponentProps<typeof StaticMarkdown> & {
  surface: 'channel' | 'email';
  enabled?: boolean;
  messageId?: string;
  controlMount?: Accessor<HTMLElement | undefined>;
};

/** The email Markdown alternative owns one primitive for its body and header action. */
export function TranslatableMarkdown(props: MarkdownProps) {
  const translation = createMessageTranslation({
    message: () => ({
      id: props.messageId ?? '',
      content: props.markdown,
    }),
    enabled: () => props.enabled !== false && !!props.messageId,
    surface: props.surface,
  });
  return (
    <>
      <TranslatedMessageBody {...props} translation={translation} />
      <TranslationControl
        translation={translation}
        surface={props.surface}
        controlMount={props.controlMount}
      />
    </>
  );
}
