import { startUiOperation } from '@app/observability/ui-operation';
import { createSolidMachine } from '@macro-inc/machine/solid';
import type { Span } from '@macro-inc/observability';
import { fromPromise, ok, type Result } from 'neverthrow';
import {
  type Accessor,
  createMemo,
  createSignal,
  onCleanup,
  untrack,
} from 'solid-js';
import type { TranslationCapabilities } from '../context/translation-capabilities';
import {
  isDifferentLanguage,
  type TranslationError,
  type TranslationMessage,
  type TranslationTarget,
} from '../core/translation';
import {
  type TranslationCommand,
  type TranslationEvent,
  type TranslationState,
  translationMachine,
} from '../core/translation-machine';
import { blockBatches } from '../queries/translate-segments';

type Translations = (string | null)[];

type TranslationOptions = TranslationCapabilities & {
  surface: 'channel' | 'email';
  enabled: Accessor<boolean>;
  content: Accessor<string>;
  message: Accessor<TranslationMessage | undefined>;
  sourceLanguage: Accessor<string | null | undefined>;
  /** Built lazily on the first Translate. */
  prepare: () => TranslationTarget | Promise<TranslationTarget>;
};

const unavailable = (): TranslationError => ({ kind: 'unavailable' });

function countFailures(translations: readonly (string | null)[]) {
  return translations.filter((translation) => translation === null).length;
}

/** Content-free counts; exclusions are keyed by registry rule id. */
function targetAttributes(target: TranslationTarget | undefined) {
  const attributes: Record<string, number> = {
    'translation.block_count': target?.blocks.length ?? 0,
    'translation.character_count':
      target?.blocks.reduce((sum, block) => sum + block.length, 0) ?? 0,
  };
  for (const [id, counts] of Object.entries(target?.exclusions ?? {})) {
    attributes[`translation.excluded.${id}.skip`] = counts.skip;
    attributes[`translation.excluded.${id}.atom`] = counts.atom;
  }
  return attributes;
}

/** One span per request; each batch is applied as it arrives, so long messages fill in. */
async function runBatches(
  target: TranslationTarget,
  span: Span,
  translate: (
    blocks: string[]
  ) => ReturnType<TranslationCapabilities['translate']>,
  isCurrent: () => boolean
): Promise<Result<Translations, TranslationError>> {
  const completed: Translations = [];
  for (const batch of blockBatches(target.blocks)) {
    const batchSpan = span.span('message.translate.batch');
    batchSpan.setAttr('translation.block_count', batch.length);
    const result = await batchSpan.run(() =>
      fromPromise(translate(batch), unavailable).andThen((result) => result)
    );
    if (result.isOk())
      batchSpan.setAttr(
        'translation.failed_blocks',
        countFailures(result.value)
      );
    else batchSpan.error('Translation request failed');
    batchSpan.end();
    if (!isCurrent() || result.isErr()) return result;

    completed.push(...result.value);
    target.apply(completed);
  }
  return ok(completed);
}

export function createTranslation(options: TranslationOptions) {
  // The memo owns one content/account/locale lifetime. Disposing its machine
  // cancels loading before any late response can reach the replacement body.
  const session = createMemo(() => {
    const language = options.language();
    const message = options.message();
    const offered =
      options.enabled() &&
      !!options.scope() &&
      !!message &&
      options.content().trim() !== '' &&
      isDifferentLanguage(options.sourceLanguage(), language);
    const [target, setTarget] = createSignal<TranslationTarget>();
    let trigger: Event | undefined;
    let request = Promise.resolve();
    onCleanup(() => untrack(target)?.restore());

    const startOperation = (name: string, cached: boolean) => {
      const operation = startUiOperation(name, {
        event: trigger,
        sampling: 'always',
        attributes: {
          'translation.surface': options.surface,
          'translation.target_language': language,
          'translation.message_type': message?.type ?? options.surface,
          'translation.local_cache_hit': cached,
          ...targetAttributes(untrack(target)),
        },
      });
      if (message) operation.span.setAttr('message.id', message.id);
      return operation;
    };

    const machine = createSolidMachine<
      TranslationState,
      TranslationEvent,
      TranslationCommand
    >({
      initial: { t: 'original' },
      def: translationMachine,
      scopes: {
        loading: (_state, dispatch) => {
          if (!message) {
            dispatch({ t: 'failed' });
            return;
          }
          const controller = new AbortController();
          const operation = startOperation('message.translate', false);
          let current = true;
          let settled = false;

          const load = async () => {
            const prepared =
              untrack(target) ?? (await operation.span.run(options.prepare));
            if (!current) return ok([]);
            setTarget(prepared);
            for (const [name, value] of Object.entries(
              targetAttributes(prepared)
            ))
              operation.span.setAttr(name, value);
            return runBatches(
              prepared,
              operation.span,
              (batch) =>
                options.translate(message, batch, language, controller.signal),
              () => current
            );
          };

          const finish = async () => {
            const result = (await fromPromise(load(), unavailable)).andThen(
              (result) => result
            );
            if (!current) return;
            settled = true;
            if (result.isErr()) {
              untrack(target)?.restore();
              operation.span.error('Translation request failed');
              operation.finish('error');
              dispatch({ t: 'failed' });
              options.onError(result.error);
              return;
            }
            operation.span.setAttr(
              'translation.failed_blocks',
              countFailures(result.value)
            );
            dispatch({ t: 'completed', translations: result.value });
            operation.afterPaint();
          };

          request = finish();
          return () => {
            current = false;
            if (settled) return;
            controller.abort();
            operation.cancel();
          };
        },
      },
      execute: (command) => {
        const restoring = command.t === 'restore';
        const operation = startOperation(
          restoring ? 'message.show_original' : 'message.translate',
          !restoring
        );
        if (command.t === 'restore') untrack(target)?.restore();
        else untrack(target)?.apply(command.translations);
        operation.afterPaint();
      },
    });

    // A message whose text is all excluded has nothing to offer once prepared.
    const visible = () => offered && target()?.blocks.length !== 0;
    return {
      visible,
      pending: () => machine.matches('loading') !== undefined,
      translated: () => machine.matches('translated') !== undefined,
      toggle: (event?: Event) => {
        if (!visible() || machine.state().t === 'loading')
          return Promise.resolve();
        trigger = event;
        machine.dispatch({ t: 'toggle' });
        return request;
      },
    };
  });

  return {
    visible: () => session().visible(),
    pending: () => session().pending(),
    translated: () => session().translated(),
    toggle: (event?: Event) => session().toggle(event),
  };
}
