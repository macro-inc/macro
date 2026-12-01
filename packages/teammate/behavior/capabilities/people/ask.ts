/**
 * One question to a model: no tools, no session, no project, so it can read
 * what people wrote and do nothing but answer. It is a side decision
 * (`context/side.ts`): the gateways a wake uses, and the same daily ledger.
 */
import type { ModelRole } from '../../agent/roles.ts';
import type { Side } from '../../context/side.ts';
import type { Ask } from './appraise.ts';
import { askTimeoutMs } from './config.ts';

/** The ledger's name for what an appraisal spent. */
const purpose = 'people.ask';

export const sideAsk =
  ({ side, role }: { readonly side: Side; readonly role: ModelRole }): Ask =>
  (prompt, { system, timeoutMs } = {}) =>
    side({
      prompt,
      role,
      timeoutMs: timeoutMs ?? askTimeoutMs,
      purpose,
      ...(system === undefined ? {} : { system }),
    });
