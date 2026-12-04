import type { EditorState } from 'lexical';
import { type Accessor, createMemo } from 'solid-js';
import { createStore } from 'solid-js/store';
import { markdownTextRuns } from '../core/markdown-segments';
import { textTarget } from './text-target';

export function createMarkdownTranslationTarget(
  state: Accessor<EditorState | null | undefined>
) {
  const snapshot = createMemo(() => {
    const current = state();
    if (!current) return;
    const [text, setText] = createStore<Record<string, string>>({});
    const target = textTarget(
      markdownTextRuns(current).map((run) => ({
        text: run.text,
        block: run.block,
        protected: run.protected,
        replace: (value) => setText(run.key, value),
      }))
    );
    return { target, text };
  });
  return {
    target: () => snapshot()?.target,
    renderText: (original: string, key: string) =>
      snapshot()?.text[key] ?? original,
  };
}
