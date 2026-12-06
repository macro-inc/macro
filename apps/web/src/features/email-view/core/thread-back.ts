import { LIST_VIEW_ID } from '@app/constants/list-views';
import type { SplitContent } from '@components/app/split-layout/layoutManager';

/**
 * Whether leaving a thread steps back through its split's history, as the
 * split's own Back does, rather than opening the Mail list: true unless the
 * thread was reached from Mail or nothing came before it in the split.
 */
export function threadBackStepsThroughHistory(
  previous: SplitContent | null
): boolean {
  if (!previous) return false;
  return previous.type !== 'component' || previous.id !== LIST_VIEW_ID.mail;
}
