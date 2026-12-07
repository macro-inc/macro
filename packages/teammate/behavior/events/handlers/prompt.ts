import type { WakeContext } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';

/** What a section is given before a wake: the wake, and where its text goes. */
export type Hook = {
  readonly wake: Pick<WakeContext, 'event' | 'request'>;
  readonly add: (text: string) => void;
};

/** One area's part of the wake's system prompt, after the charter. */
export type Section<Context> = (hook: Hook, context: Context) => Promise<void>;

/**
 * The sections every wake's system prompt ends with, in this order whatever
 * order they finish in. They are worked out at once; one that throws costs
 * only its own text, and is then reported as the handler's failure.
 */
export const sectionsInOrder = <Context extends object>(
  sections: readonly Section<Context>[]
) =>
  behavior<Context>().on(
    (sources) => sources.hooks.preWake,
    async ({ wake, add }, context) => {
      const settled = await Promise.allSettled(
        sections.map(async (section) => {
          const texts: string[] = [];
          await section({ wake, add: (text) => texts.push(text) }, context);
          return texts;
        })
      );
      for (const result of settled)
        if (result.status === 'fulfilled')
          for (const text of result.value) add(text);
      const failed = settled.find((result) => result.status === 'rejected');
      if (failed !== undefined) throw failed.reason;
    }
  );
