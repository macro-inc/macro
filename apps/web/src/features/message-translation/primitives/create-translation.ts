import { startUiOperation } from '@app/observability/ui-operation';
import { fireAndForget } from '@core/util/fireAndForget';
import { createSolidMachine } from '@macro-inc/machine/solid';
import { type Accessor, createMemo, onCleanup } from 'solid-js';
import type { TranslationCapabilities } from '../context/translation-capabilities';
import { pieceCharacters, segmentBatches } from '../core/segments';
import type {
  TranslationError,
  TranslationMessage,
  TranslationTarget,
} from '../core/translation';
import {
  type TranslationCommand,
  type TranslationEvent,
  type TranslationState,
  translationMachine,
} from '../core/translation-machine';

type TranslationOptions = TranslationCapabilities & {
  target: Accessor<TranslationTarget | undefined>;
  surface: 'channel' | 'email';
  message: Accessor<TranslationMessage | undefined>;
  sourceLanguage: Accessor<string | null | undefined>;
};

export function createTranslation(options: TranslationOptions) {
  // The memo owns one content/account/locale lifetime. Disposing its machine
  // cancels loading before any late response can reach the replacement body.
  const session = createMemo(() => {
    const target = options.target();
    const language = options.language();
    const scope = options.scope();
    const message = options.message();
    const sourceLanguage = options.sourceLanguage();
    const sourceParts = sourceLanguage?.toLowerCase().split('-') ?? [];
    const targetParts = language.toLowerCase().split('-');
    const sourceScript = sourceParts.find((part) => /^[a-z]{4}$/.test(part));
    const targetScript = targetParts.find((part) => /^[a-z]{4}$/.test(part));
    const differentScript =
      !!sourceScript && !!targetScript && sourceScript !== targetScript;
    const differentLanguage =
      !!sourceLanguage &&
      (sourceParts[0] !== targetParts[0] || differentScript);
    let trigger: Event | undefined;
    let request = Promise.resolve();
    onCleanup(() => target?.restore());

    const startOperation = (original: boolean, cached: boolean) => {
      const operation = startUiOperation(
        original ? 'message.show_original' : 'message.translate',
        {
          event: trigger,
          sampling: 'always',
          attributes: {
            'translation.surface': options.surface,
            'translation.target_language': language,
            'translation.segment_count': target?.pieces.length ?? 0,
            'translation.character_count':
              target?.pieces.reduce(
                (sum, piece) => sum + pieceCharacters(piece),
                0
              ) ?? 0,
            'translation.message_type': message?.type ?? options.surface,
            'translation.local_cache_hit': cached,
          },
        }
      );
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
          if (!target || !message) {
            dispatch({ t: 'failed' });
            return;
          }
          const controller = new AbortController();
          const operation = startOperation(false, false);
          let current = true;
          let settled = false;
          const fail = (error: TranslationError) => {
            settled = true;
            target.restore();
            operation.span.error('Translation request failed');
            operation.finish('error');
            dispatch({ t: 'failed' });
            options.onError(error);
          };
          const load = async () => {
            const completed: string[] = [];
            for (const batch of segmentBatches(target.pieces)) {
              let result: Awaited<
                ReturnType<TranslationCapabilities['translate']>
              >;
              try {
                result = await operation.run(() =>
                  options.translate(message, batch, language, controller.signal)
                );
              } catch {
                if (current) fail({ kind: 'unavailable' });
                return;
              }
              if (!current) return;
              if (result.isErr()) {
                fail(result.error);
                return;
              }
              completed.push(...result.value);
              target.apply(completed);
            }
            settled = true;
            dispatch({ t: 'completed', translations: completed });
            operation.afterPaint();
          };
          request = load();
          fireAndForget(request, 'message.translate');
          return () => {
            current = false;
            if (!settled) {
              controller.abort();
              operation.cancel();
            }
          };
        },
      },
      execute: (command) => {
        const operation = startOperation(
          command.t === 'restore',
          command.t === 'apply-cached'
        );
        if (command.t === 'restore') target?.restore();
        else target?.apply(command.translations);
        operation.afterPaint();
      },
    });

    return {
      visible: () =>
        !!scope &&
        !!message &&
        !!target?.pieces.length &&
        (machine.state().t !== 'original' || differentLanguage),
      pending: () => machine.matches('loading') !== undefined,
      translated: () => machine.matches('translated') !== undefined,
      toggle: (event?: Event) => {
        if (
          !scope ||
          !message ||
          !target?.pieces.length ||
          machine.state().t === 'loading'
        )
          return Promise.resolve();
        if (!differentLanguage && machine.state().t !== 'translated')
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
