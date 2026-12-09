/**
 * The only module shared surfaces import. A `TranslationProvider` scopes one
 * message or email body; its renderers and Translate control read it with
 * `useTranslation`. The provider reads `enable-message-translation` for a
 * translatable source and loads the feature (detection, requests, controls)
 * only once the flag is on; while it is off every scope reads as untranslated,
 * so renderers show exactly what they showed before.
 */
import { useFeatureFlag, useOptionalPosthog } from '@app/lib/analytics/posthog';
import { enableMessageTranslation } from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import { fromPromise } from 'neverthrow';
import {
  createContext,
  createMemo,
  createSignal,
  type JSX,
  Show,
  useContext,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { Translation, TranslationSource } from './core/translation';

export type { Translation, TranslationSource };

type Implementation = typeof import('./implementation');

const RETRY_MS = 30_000;
const [implementation, setImplementation] = createSignal<Implementation>();
// A failed chunk load asks the waiting scopes to try again later.
const [retries, setRetries] = createSignal(0);
let requested = false;

/** Whether the feature module was asked for; it never is while the flag is off. */
export const translationFeatureRequested = () => requested;

async function loadImplementation() {
  if (requested) return;
  requested = true;
  const loaded = await fromPromise(import('./implementation'), () => undefined);
  if (loaded.isOk()) {
    setImplementation(() => loaded.value);
    return;
  }
  setTimeout(() => {
    requested = false;
    setRetries((count) => count + 1);
  }, RETRY_MS);
}

const UNTRANSLATED: Translation = {
  visible: () => false,
  pending: () => false,
  translated: () => false,
  toggle: () => Promise.resolve(),
  content: () => undefined,
};

const TranslationContext = createContext<Translation>(UNTRANSLATED);

/** The enclosing scope's translation; untranslated outside any provider. */
export const useTranslation = () => useContext(TranslationContext);

/** Thread refreshes replace message objects; only a changed source restarts. */
const sameSource = (
  a: TranslationSource | undefined,
  b: TranslationSource | undefined
) =>
  a === b ||
  (!!a &&
    !!b &&
    a.message.type === b.message.type &&
    a.message.id === b.message.id &&
    a.format === b.format &&
    a.content === b.content);

/**
 * Scopes one message or email body. `source` is undefined while nothing is
 * translatable (deleted, hidden, another format on screen).
 */
export function TranslationProvider(props: {
  source: () => TranslationSource | undefined;
  children: JSX.Element;
}) {
  const source = createMemo(props.source, undefined, { equals: sameSource });
  const eligible = createMemo(() => !!source());
  // The flag is read only for a translatable source, and the feature only
  // runs while it is on: no detection, no request, no feature code loaded.
  const active = createMemo(() => {
    // Without PostHog (a tree that never mounts it) the flag reads off.
    if (!eligible() || !useOptionalPosthog()) return;
    const flag = useFeatureFlag(enableMessageTranslation);
    return createMemo(() => {
      if (!flag().enabled) return;
      const loaded = implementation();
      if (!loaded) {
        retries();
        fireAndForget(loadImplementation(), 'message-translation');
        return;
      }
      return loaded.createScopeTranslation(source);
    });
  });
  const current = () => active()?.();
  const translation: Translation = {
    visible: () => current()?.visible() ?? false,
    pending: () => current()?.pending() ?? false,
    translated: () => current()?.translated() ?? false,
    toggle: (event) => current()?.toggle(event) ?? Promise.resolve(),
    content: () => current()?.content(),
  };
  return (
    <TranslationContext.Provider value={translation}>
      {props.children}
    </TranslationContext.Provider>
  );
}

/**
 * The scope's Translate control, only while translation is offered. In a
 * channel row it carries `children` (a timestamp) along beside it.
 */
export function TranslationControl(props: {
  surface?: 'channel' | 'email';
  children?: JSX.Element;
}) {
  const translation = useTranslation();
  return (
    <Show when={translation.visible() ? implementation() : undefined}>
      {(loaded) => (
        <Dynamic
          component={loaded().TranslationControl}
          translation={translation}
          surface={props.surface ?? 'channel'}
        >
          {props.children}
        </Dynamic>
      )}
    </Show>
  );
}
