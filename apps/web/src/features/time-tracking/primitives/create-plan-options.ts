import type { NaturalTimeState } from '@core/natural-time/create-natural-time';
import { type Accessor, createMemo } from 'solid-js';
import {
  type PlanOption,
  type PlanUnreadReason,
  readPlanPhrase,
} from '../core/plan-phrase';

export type PlanChoices = {
  options: readonly PlanOption[];
  /** Why typed text plans nothing. */
  reason?: PlanUnreadReason | 'unavailable';
};

const NOTHING_TYPED: PlanChoices = { options: [] };

/** The spans typed text plans, read by natural_time once it has loaded. */
export function createPlanOptions(
  query: Accessor<string>,
  naturalTime: Accessor<NaturalTimeState>
): Accessor<PlanChoices> {
  return createMemo<PlanChoices>(() => {
    const phrase = query().trim();
    if (!phrase) return NOTHING_TYPED;
    const state = naturalTime();
    if (state.status === 'loading') return NOTHING_TYPED;
    if (state.status === 'failed')
      return { options: [], reason: 'unavailable' };
    const reading = readPlanPhrase(state.reader, phrase, new Date());
    if (reading.kind === 'unread')
      return { options: [], reason: reading.reason };
    return { options: reading.options };
  });
}
