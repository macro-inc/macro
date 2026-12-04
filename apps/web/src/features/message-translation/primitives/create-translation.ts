import { startUiOperation } from '@app/observability/ui-operation';
import { type Accessor, createMemo, onCleanup } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { TranslationCapabilities } from '../context/translation-capabilities';
import { pieceCharacters, segmentBatches } from '../core/segments';
import type {
  TranslationMessage,
  TranslationTarget,
} from '../core/translation';

type TranslationOptions = TranslationCapabilities & {
  target: Accessor<TranslationTarget | undefined>;
  surface: 'channel' | 'email';
  message: Accessor<TranslationMessage | undefined>;
  sourceLanguage: Accessor<string | null | undefined>;
};

export function createTranslation(options: TranslationOptions) {
  // A new content, locale, or account owns a new session. Cleanup restores DOM
  // text and cancels work, so late batches never write into a replacement body.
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
    const [state, setState] = createStore({
      pending: false,
      translated: false,
    });
    let current = true;
    let abort: AbortController | undefined;
    let translations: string[] | undefined;

    onCleanup(() => {
      current = false;
      abort?.abort();
      target?.restore();
    });

    const toggle = async (event?: Event) => {
      if (!target?.pieces.length || !scope || !message || state.pending) return;
      if (!differentLanguage && !state.translated) return;
      const operation = startUiOperation(
        state.translated ? 'message.show_original' : 'message.translate',
        {
          event,
          sampling: 'always',
          attributes: {
            'translation.surface': options.surface,
            'translation.target_language': language,
            'translation.segment_count': target.pieces.length,
            'translation.character_count': target.pieces.reduce(
              (sum, piece) => sum + pieceCharacters(piece),
              0
            ),
            'translation.message_type': message.type,
            'translation.local_cache_hit': !!translations,
          },
        }
      );
      operation.span.setAttr('message.id', message.id);
      if (state.translated) {
        target.restore();
        setState('translated', false);
        operation.afterPaint();
        return;
      }
      if (translations) {
        target.apply(translations);
        setState('translated', true);
        operation.afterPaint();
        return;
      }

      const controller = new AbortController();
      abort = controller;
      setState({ pending: true, translated: false });
      const completed: string[] = [];
      for (const batch of segmentBatches(target.pieces)) {
        const result = await operation.run(() =>
          options.translate(message, batch, language, controller.signal)
        );
        if (!current) {
          operation.cancel();
          return;
        }
        if (result.isErr()) {
          target.restore();
          setState({ pending: false, translated: false });
          operation.span.error('Translation request failed');
          operation.finish('error');
          options.onError(result.error);
          return;
        }
        completed.push(...result.value);
        target.apply(completed);
      }
      translations = completed;
      setState({ pending: false, translated: true });
      operation.afterPaint();
    };

    return {
      visible: () =>
        !!scope &&
        !!message &&
        !!target?.pieces.length &&
        (state.pending || state.translated || differentLanguage),
      pending: () => state.pending,
      translated: () => state.translated,
      toggle,
    };
  });

  return {
    visible: () => session().visible(),
    pending: () => session().pending(),
    translated: () => session().translated(),
    toggle: (event?: Event) => session().toggle(event),
  };
}
