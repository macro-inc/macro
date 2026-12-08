/**
 * The mandate a skill's run works under (`danger.ts`), for every step it
 * takes: set around the run (`underMandate`), read where steps are sent
 * (`withMandate`), so neither the skill nor its kit passes it along.
 */
import { AsyncLocalStorage } from 'node:async_hooks';
import { match } from 'ts-pattern';
import type { Step } from './browse.ts';
import type { Mandate } from './danger.ts';

const running = new AsyncLocalStorage<Mandate>();

/** Runs `work` with every browser step it takes under `mandate`. */
export const underMandate = <Value>(
  mandate: Mandate,
  work: () => Promise<Value>
): Promise<Value> => running.run(mandate, work);

/** `action` with the mandate of the run it is taken in, on the steps that can activate a control. */
export const withMandate = (action: Step): Step => {
  const mandate = running.getStore();
  if (mandate === undefined) return action;
  return match(action)
    .with(
      { kind: 'click' },
      { kind: 'check' },
      { kind: 'press' },
      { kind: 'act' },
      { kind: 'page' },
      (activating) => ({ ...activating, mandate })
    )
    .otherwise((other) => other);
};
