import type { Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Started } from '@macro-inc/muppet/utilities/boot';
import {
  atBoot,
  type Delivery,
  decide,
  type Notice,
  noticeRequest,
  read,
} from '../../capabilities/broadcast/broadcast.ts';
import {
  logStream,
  spans,
  wakeEvent,
} from '../../capabilities/broadcast/config.ts';
import type { BroadcastPorts } from '../../capabilities/broadcast/context.ts';
import { stopRefused } from '../../capabilities/broadcast/stop.ts';
import type { Base } from '../../context/index.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import type { broadcastSources } from '../sources/broadcast.ts';
import { recordOutcome } from './outcome.ts';

type Needs = Pick<Base, 'trace'> & {
  readonly log: Pick<Base['log'], 'event'>;
  readonly broadcast: BroadcastPorts;
};

/** Hands notices to their wakes without waiting, so a stop that comes next is handled at once. */
const wakeAll = (
  broadcast: Pick<BroadcastPorts, 'wake'>,
  notices: readonly Notice[]
): void => {
  for (const notice of notices)
    void trackMaintenanceTask(() => broadcast.wake(notice));
};

/**
 * One delivery: decided against the fence and the new state written (a
 * notice stays pending until its wake has run), the stop flag set (which
 * kills running scripts, and tells any brain listening on `onStop`), the
 * notices to read handed to their wakes, and only then acknowledged.
 */
export const handleBroadcast = async (
  delivery: Delivery,
  context: Needs
): Promise<void> =>
  context.trace(
    spans.handle,
    async (span) => {
      const { broadcast, log } = context;
      span.set('agent.broadcast.id', delivery.id);
      span.set('agent.broadcast.kind', delivery.kind);
      span.set('agent.broadcast.seq', delivery.seq);
      const decided = await broadcast.store.change((state) =>
        decide(state, delivery)
      );
      broadcast.stop.set(decided.state.stopped);
      wakeAll(broadcast, decided.wake);
      span.set('agent.broadcast.outcome', decided.outcome);
      span.set('agent.broadcast.woken', decided.wake.length);
      span.set('agent.broadcast.pending', decided.state.pending.length);
      await log.event(logStream, {
        id: delivery.id,
        seq: delivery.seq,
        kind: delivery.kind,
        outcome: decided.outcome,
      });
      // Not acknowledged, it comes back, and the fence acknowledges it then.
      await broadcast.harness
        .ack([delivery.id])
        .catch((error: unknown) =>
          log.event(logStream, { id: delivery.id, ack_error: String(error) })
        );
    },
    delivery.traceparent
  );

/** At boot: the stop as it was, and the notices whose wake never ran, woken unless stopped. */
export const resumeAtBoot = async (
  _started: unknown,
  { broadcast }: Pick<Needs, 'broadcast'>
): Promise<void> => {
  const { state } = await broadcast.store.change((state) => ({ state }));
  broadcast.stop.set(state.stopped);
  wakeAll(broadcast, atBoot(state));
};

type Waking = Pick<Base, 'trace'> & {
  readonly broadcast: Pick<BroadcastPorts, 'store'>;
  readonly wake: (request: string) => Promise<Woke>;
};

/**
 * A notice's wake: the agent reads it now, as a request from Macro staff.
 * Once it has run, done or failed, it is no longer pending; one a stop
 * refused stays pending, and is woken after the resume.
 */
export const wakeForNotice = (notice: Notice, context: Waking) =>
  context.trace(spans.wake, async (span) => {
    span.set('agent.broadcast.id', notice.id);
    span.set('agent.broadcast.seq', notice.seq);
    const woke = await context
      .wake(noticeRequest(notice))
      .catch(
        (error: unknown): Woke => ({ kind: 'failed', error: String(error) })
      );
    recordOutcome(span, 'agent.broadcast.wake', woke);
    if (woke.kind === 'failed' && stopRefused(woke.error)) return;
    await context.broadcast.store.change((state) => ({
      state: read(state, notice.id),
    }));
  });

export const broadcastHandlers = (
  sources: ReturnType<typeof broadcastSources>,
  notices: Source<Notice>,
  boot: { readonly sources: { readonly started: Source<Started> } }
) =>
  behavior<Needs>()
    .use(sources)
    .source({ [wakeEvent]: notices, started: boot.sources.started })
    .on((sources) => sources.broadcasts, handleBroadcast)
    .on((sources) => sources.started, resumeAtBoot)
    .on((sources) => sources[wakeEvent], wakeForNotice);
