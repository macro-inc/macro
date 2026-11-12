import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EditorState } from 'lexical';
import {
  type Accessor,
  type ComponentProps,
  createMemo,
  createSignal,
  Show,
} from 'solid-js';
import { TranslationButton } from '../components/translation-button';
import type { TranslationCapabilities } from '../context/translation-capabilities';
import type { TranslationTarget } from '../core/translation';
import { createTranslation } from '../primitives/create-translation';
import { htmlTranslationTarget } from '../primitives/html-target';
import { createMarkdownTranslationTarget } from '../primitives/markdown-target';

export type TranslatedMarkdownProps = ComponentProps<typeof StaticMarkdown> & {
  surface: 'channel' | 'email';
  capabilities: TranslationCapabilities;
  messageId?: string;
};

export function TranslatedMarkdown(props: TranslatedMarkdownProps) {
  const [stateRef, setStateRef] = createSignal<Accessor<EditorState | null>>();
  const source = createMarkdownTranslationTarget(() => stateRef()?.());
  const control = (
    <TranslationControl
      target={source.target}
      surface={props.surface}
      capabilities={props.capabilities}
      messageId={props.messageId}
    />
  );
  return (
    <div class="relative">
      <Show when={props.surface === 'email'}>{control}</Show>
      <StaticMarkdown
        {...props}
        setStateRef={(state, key) => {
          setStateRef(() => state);
          props.setStateRef?.(state, key);
        }}
        renderText={source.renderText}
        trailing={props.surface === 'channel' ? control : undefined}
      />
    </div>
  );
}

export function HtmlTranslation(props: {
  root: Accessor<ShadowRoot | undefined>;
  capabilities: TranslationCapabilities;
  messageId?: string;
}) {
  const target = createMemo(() => {
    const root = props.root();
    return root ? htmlTranslationTarget(root) : undefined;
  });
  return (
    <TranslationControl
      target={target}
      surface="email"
      capabilities={props.capabilities}
      messageId={props.messageId}
    />
  );
}

function TranslationControl(props: {
  target: Accessor<TranslationTarget | undefined>;
  surface: 'channel' | 'email';
  capabilities: TranslationCapabilities;
  messageId?: string;
}) {
  const translation = createTranslation({
    ...props.capabilities,
    target: props.target,
    surface: props.surface,
    messageId: props.messageId,
  });
  return (
    <Show when={translation.visible()}>
      <TranslationButton
        pending={translation.pending()}
        translated={translation.translated()}
        surface={props.surface}
        onClick={(event) =>
          fireAndForget(translation.toggle(event), 'message.translate')
        }
      />
    </Show>
  );
}
