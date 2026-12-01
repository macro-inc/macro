/**
 * The computer area's context: the harness's computer events, reached
 * through the agent's relay. The only file of the area that touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Base } from '../../context/index.ts';
import { type HarnessEvents, harnessEvents } from './harness.ts';

export type ComputerPorts = { readonly harness: HarnessEvents };

export const computerContext = (base: Pick<Base, 'relay'>) =>
  behavior().decorate({
    computer: {
      harness: harnessEvents({
        relay: base.relay,
        fetch: (request) => fetch(request),
      }),
    } satisfies ComputerPorts,
  });

export type ComputerContext = ContextOf<ReturnType<typeof computerContext>>;
