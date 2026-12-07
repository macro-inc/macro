import type { NaturalTimeState } from '@core/natural-time/create-natural-time';
import { type Accessor, createMemo } from 'solid-js';
import { type PlanChoices, readPlanPhrase } from '../core/plan-phrase';

const NOTHING_TYPED: PlanChoices = { options: [] };

/** The spans typed text plans now, once natural_time has loaded. */
export function planChoicesFor(
  text: string,
  state: NaturalTimeState
): PlanChoices {
  const phrase = text.trim();
  if (!phrase || state.status === 'loading') return NOTHING_TYPED;
  if (state.status === 'failed') return { options: [], reason: 'unavailable' };
  const reading = readPlanPhrase(state.reader, phrase, new Date());
  if (reading.kind === 'unread') return { options: [], reason: reading.reason };
  return { options: reading.options };
}

/** The spans typed text plans, read by natural_time once it has loaded. */
export function createPlanOptions(
  query: Accessor<string>,
  naturalTime: Accessor<NaturalTimeState>
): Accessor<PlanChoices> {
  return createMemo(() => planChoicesFor(query(), naturalTime()));
}
