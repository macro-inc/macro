/**
 * The agent's patches on each boot: one `agent.patches.boot` span and one
 * lifecycle line saying what the launcher laid (counts by status, classes
 * only), and, on an update boot with patches, a wake asking the agent to
 * check they still work on the new version.
 */
import type { Wake } from '@macro-inc/muppet/core/behavior';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Started } from '@macro-inc/muppet/utilities/boot';
import {
  statusCounts,
  verifyRequest,
} from '../../capabilities/patches/boot.ts';
import type { PatchesContext } from '../../capabilities/patches/context.ts';
import { summary } from '../../capabilities/patches/overlay.ts';
import type { Base } from '../../context/index.ts';
import { lifecycleLog } from './lifecycle.ts';

const bootSpan = 'agent.patches.boot';

type Needs = Pick<Base, 'log' | 'trace'> & PatchesContext;

/** What a boot laid, recorded; an update with patches wakes the agent to check them. */
export const patchesBooted = async (
  started: Started,
  {
    patches,
    log,
    trace,
    wake,
  }: {
    readonly patches: Pick<PatchesContext['patches'], 'booted'>;
    readonly log: Pick<Base['log'], 'event'>;
    readonly trace: Base['trace'];
    readonly wake: Wake;
  }
): Promise<void> => {
  const booted = await patches.booted();
  if (booted === undefined) return;
  await trace(bootSpan, async (span) => {
    span.set('agent.patches.mode', booted.mode);
    span.set('agent.patches.count', booted.patches.length);
    for (const [status, count] of Object.entries(statusCounts(booted)))
      span.set(`agent.patches.${status}`, count);
    if (booted.problem !== undefined) span.fail?.('overlay-problem');
    await log.event(lifecycleLog, {
      boot: started.bootId,
      patches: booted.patches.map(({ package: name, version, status }) => ({
        package: name,
        version,
        status,
      })),
      ...(booted.problem === undefined ? {} : { problem: booted.problem }),
      line: summary(booted.patches),
    });
  });
  if (started.reason === 'update' && booted.patches.length > 0)
    // The boot doesn't wait on the agent's work; a wake that can't run is said.
    void wake(verifyRequest(started.versions.runtime, booted))
      .then((woke) =>
        woke.kind === 'failed'
          ? log.event(lifecycleLog, {
              boot: started.bootId,
              patches_wake: 'failed',
            })
          : undefined
      )
      .catch((error: unknown) =>
        log.event(lifecycleLog, {
          boot: started.bootId,
          patches_wake: 'failed',
          error: error instanceof Error ? error.name : 'unknown',
        })
      );
};

export const patchesHandlers = (boot: {
  readonly sources: { readonly started: Source<Started> };
}) =>
  behavior<Needs>()
    .source({ started: boot.sources.started })
    .on((sources) => sources.started, patchesBooted);
