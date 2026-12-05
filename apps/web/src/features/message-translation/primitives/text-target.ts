import { planTranslation, type SegmentRun } from '../core/segments';
import type { TranslationTarget } from '../core/translation';

export type TextRun = SegmentRun & { replace: (text: string) => void };

/** One snapshot for a rendered AST or DOM tree. Original text never changes. */
export function textTarget(runs: readonly TextRun[]): TranslationTarget {
  const plan = planTranslation(runs);
  return {
    pieces: plan.pieces,
    apply(translations) {
      const values = plan.render(translations);
      for (const [index, run] of runs.entries()) {
        if (!run.protected) run.replace(values[index]);
      }
    },
    restore() {
      for (const run of runs) {
        if (!run.protected) run.replace(run.text);
      }
    },
  };
}
