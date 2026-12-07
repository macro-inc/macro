/**
 * The only module shared surfaces import. It reads `enable-message-translation`
 * for eligible messages and loads the feature (detection, requests, controls)
 * only once the flag is on; while it is off this renders exactly what the
 * surfaces rendered before.
 */
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { enableMessageTranslation } from '@core/constant/featureFlags';
import {
  type Accessor,
  type ComponentProps,
  createMemo,
  createSignal,
  type JSX,
  Show,
  splitProps,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { TranslationHandle } from './core/translation';

type Implementation = typeof import('./implementation');

const RETRY_MS = 30_000;
const [implementation, setImplementation] = createSignal<Implementation>();
// A failed chunk load asks the waiting messages to try again later.
const [retries, setRetries] = createSignal(0);
let requested = false;

/** Whether the feature module was asked for; it never is while the flag is off. */
export const translationFeatureRequested = () => requested;

function loadImplementation() {
  if (requested) return;
  requested = true;
  import('./implementation').then(
    (module) => setImplementation(() => module),
    () =>
      setTimeout(() => {
        requested = false;
        setRetries((count) => count + 1);
      }, RETRY_MS)
  );
}

/**
 * The feature's own primitive while the flag is on for an eligible message,
 * otherwise nothing: no detection, no request, no feature code loaded.
 */
function whenEnabled<T>(
  enabled: Accessor<boolean>,
  create: (loaded: Implementation) => T
): Accessor<T | undefined> {
  const eligible = createMemo(enabled);
  const active = createMemo(() => {
    if (!eligible()) return;
    const flag = useFeatureFlag(enableMessageTranslation);
    return createMemo(() => {
      if (!flag().enabled) return;
      const loaded = implementation();
      if (!loaded) {
        retries();
        loadImplementation();
        return;
      }
      return create(loaded);
    });
  });
  return () => active()?.();
}

function handle(
  current: Accessor<TranslationHandle | undefined>
): TranslationHandle {
  return {
    visible: () => current()?.visible() ?? false,
    pending: () => current()?.pending() ?? false,
    translated: () => current()?.translated() ?? false,
    toggle: (event?: Event) => current()?.toggle(event) ?? Promise.resolve(),
  };
}

type MessageTranslationOptions = {
  message: Accessor<{ id: string; content: string }>;
  enabled: Accessor<boolean>;
  surface?: 'channel' | 'email';
  /** The part of a translated message the row renders, as it renders the original. */
  display?: (markdown: string) => string;
};

/** The row owns one state shared by its body, timestamp and menu. */
export function createMessageTranslation(options: MessageTranslationOptions) {
  const current = whenEnabled(options.enabled, (loaded) =>
    loaded.createMessageTranslation(options)
  );
  return {
    ...handle(current),
    /** The server's translation of the stored Markdown, while shown. */
    translatedMarkdown: () => current()?.translatedMarkdown(),
  };
}

export type MessageTranslation = ReturnType<typeof createMessageTranslation>;

/** The translated sanitized HTML goes to the existing email body renderer. */
export function createEmailTranslation(options: {
  html: Accessor<string>;
  messageId: Accessor<string | undefined>;
  enabled: Accessor<boolean>;
  onChange: (html: string | undefined) => void;
}): TranslationHandle {
  return handle(
    whenEnabled(options.enabled, (loaded) =>
      loaded.createEmailTranslation(options)
    )
  );
}

/** Show original renders the stored Markdown; translated, the server's Markdown. */
export function TranslatedMessageBody(
  props: ComponentProps<typeof StaticMarkdown> & {
    translation?: MessageTranslation;
  }
) {
  const [local, markdownProps] = splitProps(props, ['translation']);
  return (
    <StaticMarkdown
      {...markdownProps}
      markdown={local.translation?.translatedMarkdown() ?? props.markdown}
    />
  );
}

export function TranslationControl(props: {
  translation?: TranslationHandle;
  surface: 'channel' | 'email';
  controlMount?: Accessor<HTMLElement | undefined>;
}) {
  return (
    <Show when={props.translation?.visible() ? implementation() : undefined}>
      {(loaded) => (
        <Dynamic
          component={loaded().TranslationControl}
          translation={props.translation}
          surface={props.surface}
          controlMount={props.controlMount}
        />
      )}
    </Show>
  );
}

/** The channel control beside a timestamp, which it can carry along. */
export function MessageTranslationAction(props: {
  translation?: TranslationHandle;
  children?: JSX.Element;
}) {
  return (
    <Show when={props.translation?.visible()}>
      <span class="inline-flex items-center gap-1 align-middle shrink-0 self-center">
        {props.children}
        <TranslationControl translation={props.translation} surface="channel" />
      </span>
    </Show>
  );
}

/** The email Markdown alternative owns one primitive for its body and header action. */
export function TranslatableMarkdown(
  props: ComponentProps<typeof StaticMarkdown> & {
    surface: 'channel' | 'email';
    enabled?: boolean;
    messageId?: string;
    controlMount?: Accessor<HTMLElement | undefined>;
  }
) {
  const [local, markdownProps] = splitProps(props, [
    'surface',
    'enabled',
    'messageId',
    'controlMount',
  ]);
  const translation = createMessageTranslation({
    message: () => ({
      id: local.messageId ?? '',
      content: props.markdown,
    }),
    enabled: () => local.enabled !== false && !!local.messageId,
    surface: local.surface,
  });
  return (
    <>
      <TranslatedMessageBody {...markdownProps} translation={translation} />
      <TranslationControl
        translation={translation}
        surface={local.surface}
        controlMount={local.controlMount}
      />
    </>
  );
}
