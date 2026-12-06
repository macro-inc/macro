import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { SecretsContext } from '../../capabilities/secrets/context.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';

/**
 * Where the secrets area's events come from: `answers` is the id of each
 * request card the vault says a person answered or declined. Reading it
 * first opens the stream, so a command that builds the behavior opens no
 * socket.
 */
export const secretsSources = (context: Pick<SecretsContext, 'secrets'>) =>
  behavior().source({
    answers: maintenanceSource(source(context.secrets.answers()), 'dependent'),
  });
