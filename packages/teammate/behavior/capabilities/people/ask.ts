/**
 * One question to a model: no tools, no session, no project, so it can read
 * what people wrote and do nothing but answer. It is a side decision
 * (`context/side.ts`): the gateways a wake uses, and the same daily ledger.
 */
import type { ModelChoice } from '../../agent/pi/models.ts';
import type { Side } from '../../context/side.ts';
import type { Ask } from './appraise.ts';
import { askTimeoutMs } from './config.ts';

/** The ledger's name for what an appraisal spent. */
const purpose = 'people.ask';

export const sideAsk =
  ({
    side,
    defaultModel,
  }: {
    readonly side: Side;
    readonly defaultModel: ModelChoice;
  }): Ask =>
  (prompt, { model, system, timeoutMs } = {}) =>
    side({
      prompt,
      model: model ?? defaultModel,
      timeoutMs: timeoutMs ?? askTimeoutMs,
      purpose,
      ...(system === undefined ? {} : { system }),
    });
