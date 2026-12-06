import {
  StaticLexical,
  StaticMarkdown,
} from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { fireAndForget } from '@core/util/fireAndForget';
import { onElementConnect } from '@core/util/onElementConnect';
import type { EditorState } from 'lexical';
import {
  type Accessor,
  type ComponentProps,
  createEffect,
  createSignal,
  type JSX,
  onCleanup,
  Show,
} from 'solid-js';
import { Portal } from 'solid-js/web';
import { TranslationButton } from '../components/translation-button';
import {
  MarkdownTranslationProvider,
  useMarkdownTranslation,
} from '../context/markdown-translation-context';
import type { TranslationCapabilities } from '../context/translation-capabilities';
import type { TranslationTarget } from '../core/translation';
import { createTranslation } from '../primitives/create-translation';
import { htmlTranslationTarget } from '../primitives/html-target';
import { createMarkdownTranslationTarget } from '../primitives/markdown-target';

export type TranslatedMarkdownProps = ComponentProps<typeof StaticMarkdown> & {
  surface: 'channel' | 'email';
  capabilities: TranslationCapabilities;
  messageId?: string;
  sourceLanguage?: string | null;
  controlMount?: Accessor<HTMLElement | undefined>;
};

/** One lifetime for the rendered text and its separately placed action. */
export function MarkdownTranslationScope(props: {
  surface: 'channel' | 'email';
  capabilities: TranslationCapabilities;
  messageId?: string;
  sourceLanguage?: string | null;
  children: JSX.Element;
}) {
  const [stateRef, setStateRef] = createSignal<Accessor<EditorState | null>>();
  const source = createMarkdownTranslationTarget(() => stateRef()?.());
  const translation = createTranslation({
    ...props.capabilities,
    target: source.target,
    surface: props.surface,
    message: () =>
      props.messageId
        ? { type: props.surface, id: props.messageId }
        : undefined,
    sourceLanguage: () => props.sourceLanguage,
  });
  return (
    <MarkdownTranslationProvider
      value={{
        source,
        setStateRef: (state) => setStateRef(() => state),
        translation,
        surface: props.surface,
      }}
    >
      {props.children}
    </MarkdownTranslationProvider>
  );
}

export function ScopedTranslationMarkdown(
  props: ComponentProps<typeof StaticMarkdown>
) {
  const context = useMarkdownTranslation();
  if (!context) return <StaticMarkdown {...props} />;
  onCleanup(() => context?.setStateRef(undefined));
  return (
    <>
      <div hidden={context?.source.translatedState() !== undefined}>
        <StaticMarkdown
          {...props}
          setStateRef={(state, key) => {
            context?.setStateRef(state);
            props.setStateRef?.(state, key);
          }}
        />
      </div>
      <Show when={context?.source.translatedState()}>
        {(state) => (
          <StaticLexical
            serializedState={state()}
            theme={props.theme}
            singleLine={props.singleLine}
            promptBlocks={props.promptBlocks}
          />
        )}
      </Show>
    </>
  );
}

export function MarkdownTranslationAction(props: { children?: JSX.Element }) {
  const context = useMarkdownTranslation();
  if (!context) return;
  return (
    <Show when={context.translation.visible()}>
      <span class="inline-flex items-center gap-1 align-middle shrink-0">
        {props.children}
        <TranslationButton
          pending={context.translation.pending()}
          translated={context.translation.translated()}
          surface="channel"
          onClick={(event) =>
            fireAndForget(
              context.translation.toggle(event),
              'message.translate'
            )
          }
        />
      </span>
    </Show>
  );
}

export function TranslatedMarkdown(props: TranslatedMarkdownProps) {
  return (
    <MarkdownTranslationScope {...props}>
      <ScopedTranslationMarkdown {...props} />
      <ScopedTranslationControl controlMount={props.controlMount} />
    </MarkdownTranslationScope>
  );
}

function ScopedTranslationControl(props: {
  controlMount?: Accessor<HTMLElement | undefined>;
}) {
  const context = useMarkdownTranslation();
  if (!context)
    throw new Error('Translation control requires a translation scope');
  return (
    <TranslationControl
      translation={context.translation}
      surface={context.surface}
      controlMount={props.controlMount}
    />
  );
}

export function HtmlTranslation(props: {
  root: Accessor<ShadowRoot | undefined>;
  capabilities: TranslationCapabilities;
  messageId?: string;
  sourceLanguage?: string | null;
  controlMount?: Accessor<HTMLElement | undefined>;
}) {
  const [target, setTarget] = createSignal<TranslationTarget>();
  createEffect(() => {
    const root = props.root();
    setTarget(undefined);
    if (!root) return;
    let current = true;
    onCleanup(() => {
      current = false;
    });
    onElementConnect(root.host, () => {
      if (current) setTarget(htmlTranslationTarget(root));
    });
  });
  const translation = createTranslation({
    ...props.capabilities,
    target,
    surface: 'email',
    message: () =>
      props.messageId ? { type: 'email', id: props.messageId } : undefined,
    sourceLanguage: () => props.sourceLanguage,
  });
  return (
    <TranslationControl
      translation={translation}
      surface="email"
      controlMount={props.controlMount}
    />
  );
}

function TranslationControl(props: {
  translation: ReturnType<typeof createTranslation>;
  surface: 'channel' | 'email';
  controlMount?: Accessor<HTMLElement | undefined>;
}) {
  const control = (
    <Show when={props.translation.visible()}>
      <TranslationButton
        pending={props.translation.pending()}
        translated={props.translation.translated()}
        surface={props.surface}
        onClick={(event) =>
          fireAndForget(props.translation.toggle(event), 'message.translate')
        }
      />
    </Show>
  );
  return (
    <Show when={props.controlMount} fallback={control}>
      {(mount) => (
        <Show when={mount()()}>
          {(element) => <Portal mount={element()}>{control}</Portal>}
        </Show>
      )}
    </Show>
  );
}
