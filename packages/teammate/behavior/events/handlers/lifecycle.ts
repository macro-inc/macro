/**
 * The agent's own boots. Every boot is one `agent.lifecycle.started` span
 * and one line in the lifecycle log, saying why it is up (first boot,
 * restart, crash, update, a move to another host), what it runs and ran
 * before, and how long it was down: so a crash is never mistaken for a quiet
 * day, and an update is on record. This handler only reports: it settles
 * no work. Settling jobs a restart cut off is the job store's, in a handler
 * of its own on the same event.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Started } from '@macro-inc/muppet/utilities/boot';
import { match } from 'ts-pattern';
import type { Base } from '../../context/index.ts';

/** Where boots are written down. */
export const lifecycleLog = 'lifecycle';
const startedSpan = 'agent.lifecycle.started';

/** One line saying what this boot was, for the log a person reads. */
export const bootLine = (started: Started): string => {
  const was = started.previous?.versions.runtime;
  const now = started.versions.runtime;
  const down =
    started.downMs === undefined
      ? ''
      : `, down ${Math.round(started.downMs / 1000)} s`;
  return match(started.reason)
    .with('first_boot', () => `First boot on ${now}`)
    .with(
      'update',
      () => `Updated to ${now}${was === undefined ? '' : ` from ${was}`}${down}`
    )
    .with(
      'host_move',
      () => `Moved to ${started.versions.host ?? 'another host'}${down}`
    )
    .with('restart', () => `Restarted${down}`)
    .with(
      'crash',
      () => `Up again after stopping without a clean shutdown${down}`
    )
    .exhaustive();
};

export const lifecycleHandlers = (boot: {
  readonly sources: { readonly started: Source<Started> };
}) =>
  behavior<Pick<Base, 'log' | 'trace'>>()
    .source({ started: boot.sources.started })
    .on(
      (sources) => sources.started,
      (started, { log, trace }) =>
        trace(startedSpan, async (span) => {
          span.set('agent.boot.reason', started.reason);
          span.set('agent.boot.version', started.versions.runtime);
          if (started.previous !== undefined) {
            span.set(
              'agent.boot.previous_version',
              started.previous.versions.runtime
            );
            span.set('agent.boot.previous_clean', started.previous.clean);
          }
          if (started.downMs !== undefined)
            span.set('agent.boot.down_ms', started.downMs);
          await log.event(lifecycleLog, {
            boot: started.bootId,
            reason: started.reason,
            versions: started.versions,
            ...(started.previous === undefined
              ? {}
              : { previous: started.previous }),
            ...(started.downMs === undefined ? {} : { downMs: started.downMs }),
            line: bootLine(started),
          });
        })
    );
