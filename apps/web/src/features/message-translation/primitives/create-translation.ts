import { startUiOperation } from '@app/observability/ui-operation';
import { type Accessor, createMemo, createResource, onCleanup } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { TranslationCapabilities } from '../context/translation-capabilities';
import { segmentBatches } from '../core/segments';
import type { TranslationTarget } from '../core/translation';

type TranslationOptions = TranslationCapabilities & {
  target: Accessor<TranslationTarget | undefined>;
  surface: 'channel' | 'email';
  messageId?: string;
};

export function createTranslation(options: TranslationOptions) {
  // A new content, locale, or account owns a new session. Cleanup restores DOM
  // text and cancels work, so late batches never write into a replacement body.
  const session = createMemo(() => {
    const target = options.target();
    const language = options.language();
    const scope = options.scope();
    const [state, setState] = createStore({
      pending: false,
      translated: false,
    });
    const [sameLanguage] = createResource(
      () => target?.segments.join(' ').slice(0, 4000),
      (text) => options.detectLanguage(text, language)
    );
    let current = true;
    let abort: AbortController | undefined;
    let translations: string[] | undefined;

    onCleanup(() => {
      current = false;
      abort?.abort();
      target?.restore();
    });

    const toggle = async (event?: Event) => {
      if (!target?.segments.length || !scope || state.pending) return;
      const operation = startUiOperation(
        state.translated ? 'message.show_original' : 'message.translate',
        {
          event,
          sampling: 'always',
          attributes: {
            'translation.surface': options.surface,
            'translation.target_language': language,
            'translation.segment_count': target.segments.length,
            'translation.character_count': target.segments.join('').length,
            'translation.local_cache_hit': !!translations,
          },
        }
      );
      if (options.messageId)
        operation.span.setAttr('message.id', options.messageId);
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
      for (const batch of segmentBatches(target.segments)) {
        const result = await operation.run(() =>
          options.translate(batch, language, controller.signal)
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
        !!target?.segments.length &&
        (state.pending ||
          state.translated ||
          !(sameLanguage.state === 'ready' && sameLanguage() === true)),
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
