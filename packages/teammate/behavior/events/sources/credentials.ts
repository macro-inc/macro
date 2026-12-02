import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { CredentialsContext } from '../../capabilities/credentials/context.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';

/**
 * Where the credentials area's events come from: `listeners` is a wake one
 * of the agent's listeners asks for (a message, a stop, its daily limit).
 * Reading it first starts the declared listeners, so a command that builds
 * the behavior opens no socket.
 */
export const credentialsSources = (
  context: Pick<CredentialsContext, 'listenerWakes'>
) =>
  behavior().source({
    listeners: maintenanceSource(source(context.listenerWakes()), 'dependent'),
  });
