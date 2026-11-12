import { replaceTextSegments, textSegments } from '../core/segments';
import type { TranslationTarget } from '../core/translation';

export type TextRun = { text: string; replace: (text: string) => void };

/** One snapshot for a rendered AST or DOM tree. Original text never changes. */
export function textTarget(runs: readonly TextRun[]): TranslationTarget {
  const entries = runs.map((run) => ({ run, slices: textSegments(run.text) }));
  return {
    segments: entries.flatMap(({ slices }) =>
      slices.map((slice) => slice.text)
    ),
    apply(translations) {
      let offset = 0;
      for (const { run, slices } of entries) {
        run.replace(
          replaceTextSegments(
            run.text,
            slices,
            translations.slice(offset, offset + slices.length)
          )
        );
        offset += slices.length;
      }
    },
    restore() {
      for (const { run } of entries) run.replace(run.text);
    },
  };
}
