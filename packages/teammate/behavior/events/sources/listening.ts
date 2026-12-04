import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { ListeningContext } from '../../capabilities/listening/context.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';

/**
 * Where the listening area's events come from: `listening` is a wake a
 * session asks for (what it listens for heard, the agent's name said, its
 * end). Nothing listens until a session is started.
 */
export const listeningSources = (
  context: Pick<ListeningContext, 'listeningWakes'>
) =>
  behavior().source({
    listening: maintenanceSource(source(context.listeningWakes()), 'dependent'),
  });
