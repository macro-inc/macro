/**
 * The self area's context: how it reaches the harness's work log for its
 * Activity rows and revert requests. The only file of the area that touches
 * the network.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Base } from '../../context/index.ts';
import type { Relayed } from './activity.ts';

export const selfContext = (base: Base) =>
  behavior<Base>().decorate({
    selfActivity: {
      relay: base.relay,
      fetch: (request: Request) => fetch(request),
    } satisfies Relayed,
  });

export type SelfContext = ContextOf<ReturnType<typeof selfContext>>;
