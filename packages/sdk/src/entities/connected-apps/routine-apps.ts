import type { MacroClient } from '../../utils/client';
import type { Routine } from '../routines/routine';
import { ConnectedApp } from './connected-app';

/**
 * The apps outside Macro a routine lists (its `apps`), as its code step
 * reaches them: in the owner's accounts, and only those the owner has
 * connected. A routine's code step receives it as `apps`; `Key` is the
 * union of the slugs the routine lists, so code names no other app.
 *
 * Calls run while the routine runs, with no model and nobody to ask: under
 * the rules its Ask AI step runs under, a tool its app would have the owner
 * confirm is refused. A dry run lists the apps and their tools and calls
 * none: each call returns an empty result.
 *
 * ```typescript
 * export async function main({ apps, knobs, run }: StepContext) {
 *   const stripe = await apps.get('stripe');
 *   const charges = await stripe.call('list_charges', { limit: 100 });
 *   if (charges.isError) throw new Error(`Stripe: ${JSON.stringify(charges.content)}`);
 *   return { charges: charges.structuredContent };
 * }
 * ```
 */
export class RoutineApps<Key extends string = string> {
  /** @internal */
  constructor(
    private readonly client: MacroClient,
    /** The routine whose code step reaches these apps. */
    readonly routine: Routine,
  ) {}

  /**
   * The apps the routine lists that its owner has connected.
   *
   * @readonly
   * @openworld
   * @mcp-exclude Only a routine's running code step reaches its apps.
   */
  list(): Promise<ConnectedApp[]> {
    return ConnectedApp.ofRoutine(this.client, this.routine);
  }

  /**
   * The listed app `key` (its slug, e.g. `stripe`). Throws when its owner
   * hasn't connected it, naming the ones they have.
   *
   * @readonly
   * @openworld
   * @mcp-exclude Only a routine's running code step reaches its apps.
   */
  async get(key: Key): Promise<ConnectedApp> {
    const apps = await this.list();
    const app = apps.find((candidate) => candidate.key === key);
    if (!app) {
      const connected = apps.map((candidate) => candidate.key).join(', ');
      throw new Error(
        `The routine's owner hasn't connected ${key}; connected: ${connected || 'none'}. Ask them to connect it in Settings → Connections.`,
      );
    }
    return app;
  }

  /** Serialize the routine, not its client. */
  toJSON() {
    return { routine: this.routine.toJSON() };
  }
}
