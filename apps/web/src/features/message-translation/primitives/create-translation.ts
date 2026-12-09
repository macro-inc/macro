import { startUiOperation } from '@app/observability/ui-operation';
import { createSolidMachine } from '@macro-inc/machine/solid';
import { err, fromPromise, ok } from 'neverthrow';
import {
  type Accessor,
  createMemo,
  createSignal,
  onCleanup,
  untrack,
} from 'solid-js';
import type { TranslationCapabilities } from '../context/translation-capabilities';
import { offerReason } from '../core/detect-language';
import type { TranslationError, TranslationSource } from '../core/translation';
import {
  type TranslationCommand,
  type TranslationEvent,
  type TranslationState,
  translationMachine,
} from '../core/translation-machine';
import {
  cachedDetection,
  type Detection,
  detectionKey,
  emailDetectionText,
  scheduleDetection,
} from './language-detection';

type TranslationOptions = TranslationCapabilities & {
  enabled: Accessor<boolean>;
  /** Undefined while nothing is translatable; a reply in another format fails. */
  source: Accessor<TranslationSource | undefined>;
  /** Show the translated content, or the original when undefined. */
  show: (content: string | undefined) => void;
};

/** Prose to detect from, read in idle time: email HTML without its chrome. */
function detectionText(source: TranslationSource) {
  if (source.detectionText) return source.detectionText();
  return source.format === 'html'
    ? emailDetectionText(source.content)
    : source.content;
}

const unavailable = (): TranslationError => ({ kind: 'unavailable' });

export function createTranslation(options: TranslationOptions) {
  // The memo owns one source/account/locale lifetime. Disposing its machine
  // cancels loading before any late response can reach the replacement body.
  const session = createMemo(() => {
    const language = options.language();
    const source = options.source();
    const message = source?.message;
    const eligible =
      options.enabled() &&
      !!options.scope() &&
      !!source &&
      source.content.trim() !== '';
    const key = source ? detectionKey(source.message.id, source.content) : '';
    const [detection, setDetection] = createSignal<Detection | undefined>(
      eligible ? cachedDetection(key) : undefined
    );
    if (source && eligible && !untrack(detection))
      onCleanup(
        scheduleDetection(key, () => detectionText(source), setDetection)
      );
    const reason = () => {
      const detected = detection();
      return detected ? offerReason(detected.language, language) : undefined;
    };
    const visible = () => eligible && reason() === 'different-language';
    let trigger: Event | undefined;
    let request = Promise.resolve();
    onCleanup(() => options.show(undefined));

    const startOperation = (name: string, cached: boolean) => {
      const operation = startUiOperation(name, {
        event: trigger,
        sampling: 'always',
        attributes: {
          'translation.surface': message?.type ?? 'unknown',
          'translation.target_language': language,
          'translation.local_cache_hit': cached,
          'translation.detected_language':
            untrack(detection)?.language ?? 'undetected',
          'translation.offer': untrack(reason) ?? 'undetected',
          'translation.character_count': source?.content.length ?? 0,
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
          if (!source || !message) {
            dispatch({ t: 'failed' });
            return;
          }
          const controller = new AbortController();
          const operation = startOperation('message.translate', false);
          let current = true;
          let settled = false;

          const finish = async () => {
            const result = (
              await fromPromise(
                operation.span.run(() =>
                  options.translate(message, language, controller.signal)
                ),
                unavailable
              )
            )
              .andThen((result) => result)
              .andThen((reply) =>
                reply.alreadyInTarget || reply.format === source.format
                  ? ok(reply)
                  : err<never, TranslationError>({ kind: 'invalid-response' })
              );
            if (!current) return;
            settled = true;
            if (result.isErr()) {
              operation.span.setAttr('translation.error', result.error.kind);
              operation.span.error('Translation request failed');
              operation.finish('error');
              dispatch({ t: 'failed' });
              options.onError(result.error);
              return;
            }
            const reply = result.value;
            if (reply.alreadyInTarget) {
              operation.span.setAttr('translation.already_in_target', true);
              operation.afterPaint();
              dispatch({ t: 'failed' });
              options.onAlreadyInTarget(language);
              return;
            }
            options.show(reply.content);
            dispatch({ t: 'completed', content: reply.content });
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
        options.show(command.t === 'restore' ? undefined : command.content);
        operation.afterPaint();
      },
    });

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
