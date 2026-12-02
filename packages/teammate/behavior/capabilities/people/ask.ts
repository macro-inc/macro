/**
 * One question to a model: no tools, no session, no project, so it can read
 * what people wrote and do nothing but answer. It is a side decision
 * (`context/side.ts`): the gateways a wake uses, and the same daily ledger.
 */
import type { ModelChoice } from '../../agent/pi/models.ts';
import type { Side } from '../../context/side.ts';
import type { Ask } from './appraise.ts';
import { askTimeoutMs } from './config.ts';

export const sideAsk =
  ({
    side,
    defaultModel,
    purpose,
  }: {
    readonly side: Side;
    readonly defaultModel: ModelChoice;
    /** The ledger's name for what it spent, e.g. `people.ask`. */
    readonly purpose: string;
  }): Ask =>
  // TypeScript 7.1.0-beta drops the contextual type of a destructured
  // parameter with a default (fixed in 7.1 nightlies); annotate until 7.1 ships.
  (prompt, { model, system, timeoutMs }: Parameters<Ask>[1] = {}) =>
    side({
      prompt,
      model: model ?? defaultModel,
      timeoutMs: timeoutMs ?? askTimeoutMs,
      purpose,
      ...(system === undefined ? {} : { system }),
    });
