import type { Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Started } from '@macro-inc/muppet/utilities/boot';
import {
  atBoot,
  type Delivery,
  decide,
  failedOnce,
  follow,
  type Notice,
  NoticeWake,
  noticeRequest,
  noticeSection,
  read,
} from '../../capabilities/broadcast/broadcast.ts';
import {
  logStream,
  macroNoticeEvent,
  noticeAttempts,
  spans,
} from '../../capabilities/broadcast/config.ts';
import type { BroadcastPorts } from '../../capabilities/broadcast/context.ts';
import type { Pull } from '../../capabilities/broadcast/harness.ts';
import { stopRefused } from '../../capabilities/broadcast/stop.ts';
import type { Base } from '../../context/index.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import type { broadcastSources } from '../sources/broadcast.ts';
import { recordOutcome } from './outcome.ts';
import type { Section } from './prompt.ts';

type Needs = Pick<Base, 'trace'> & {
  readonly log: Pick<Base['log'], 'event'>;
  readonly broadcast: BroadcastPorts;
};

/**
 * Hands notices to their wakes without waiting, so a stop that comes next
 * is handled at once. One whose wake fails to run at all is logged: it is
 * still pending, and the next boot or resume wakes it.
 */
const wakeAll = (
  { broadcast, log }: Pick<Needs, 'broadcast' | 'log'>,
  notices: readonly Notice[]
): void => {
  for (const notice of notices)
    void trackMaintenanceTask(() =>
      broadcast
        .wake(notice)
        .catch((error: unknown) =>
          log.event(logStream, { id: notice.id, wake_error: String(error) })
        )
    );
};

/**
 * One delivery: a notice decided against the fence and the new state
 * written (it stays pending until its wake has run) and handed to its wake;
 * a stop or resume only recorded, since the pull's standing decides. It is
 * acknowledged with the rest of its pull.
 */
const handleDelivery = (delivery: Delivery, context: Needs): Promise<void> =>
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
      wakeAll(context, decided.wake);
      span.set('agent.broadcast.outcome', decided.outcome);
      span.set('agent.broadcast.woken', decided.wake.length);
      span.set('agent.broadcast.pending', decided.state.pending.length);
      await log.event(logStream, {
        id: delivery.id,
        seq: delivery.seq,
        kind: delivery.kind,
        outcome: decided.outcome,
      });
    },
    delivery.traceparent
  );

/**
 * One pull. First the standing: stopped while a stop stands, written and
 * then set on the flag (which kills running scripts, and tells any brain
 * listening on `onStop`); a resume wakes what is pending. Then each
 * delivery in order, and only then are they acknowledged, with the ids of
 * those that couldn't be read, so those don't come back forever. One that
 * failed throws before the acknowledgement, and the pull comes back.
 */
export const handlePull = async (
  pulled: Pull,
  context: Needs
): Promise<void> => {
  const { broadcast, log, trace } = context;
  const followed = await broadcast.store.change((state) =>
    follow(state, pulled.standing)
  );
  broadcast.stop.set(followed.state.stopped);
  wakeAll(context, followed.wake);
  if (followed.outcome !== 'unchanged')
    await trace(spans.standing, async (span) => {
      span.set('agent.broadcast.outcome', followed.outcome);
      if (pulled.standing !== null)
        span.set('agent.broadcast.seq', pulled.standing.seq);
      span.set('agent.broadcast.woken', followed.wake.length);
    });
  for (const delivery of pulled.deliveries)
    await handleDelivery(delivery, context);
  const ids = [...pulled.deliveries.map(({ id }) => id), ...pulled.unreadable];
  if (pulled.unreadable.length > 0)
    await log.event(logStream, { unreadable: pulled.unreadable });
  // Not acknowledged, they come back, and the fence takes them then.
  await broadcast.harness
    .ack(ids)
    .catch((error: unknown) =>
      log.event(logStream, { ids, ack_error: String(error) })
    );
};

/** At boot: the stop as it was, and the notices whose wake never ran, woken unless stopped. */
export const resumeAtBoot = async (
  _started: unknown,
  context: Pick<Needs, 'broadcast' | 'log'>
): Promise<void> => {
  const { broadcast } = context;
  const { state } = await broadcast.store.change((state) => ({ state }));
  broadcast.stop.set(state.stopped);
  wakeAll(context, atBoot(state));
};

type Waking = Pick<Base, 'trace'> & {
  readonly log: Pick<Base['log'], 'event'>;
  readonly broadcast: Pick<BroadcastPorts, 'store' | 'stop'>;
  readonly wake: (request: string) => Promise<Woke>;
};

/**
 * A notice's wake: the agent reads it now, as a request from Macro staff.
 * Once it is done, it is no longer pending. One that failed because of a
 * stop stays pending for the resume. One that failed any other way (the
 * provider down, a transport error, its time limit) stays pending for the
 * next boot or resume, until it has failed `noticeAttempts` times.
 */
export const wakeForNotice = (notice: NoticeWake, context: Waking) =>
  context.trace(spans.wake, async (span) => {
    span.set('agent.broadcast.id', notice.noticeId);
    const woke = await context
      .wake(noticeRequest())
      .catch(
        (error: unknown): Woke => ({ kind: 'failed', error: String(error) })
      );
    recordOutcome(span, 'agent.broadcast.wake', woke);
    const { broadcast, log } = context;
    if (woke.kind === 'done') {
      await broadcast.store.change((state) => ({
        state: read(state, notice.noticeId),
      }));
      return;
    }
    // A stop that refused it, or that landed while it ran, keeps it for the resume.
    if (stopRefused(woke.error) || broadcast.stop.stopped()) return;
    const { dropped } = await broadcast.store.change((state) =>
      failedOnce(state, notice.noticeId, noticeAttempts)
    );
    span.set('agent.broadcast.dropped', dropped);
    await log.event(logStream, {
      id: notice.noticeId,
      wake_error: woke.error,
      outcome: dropped ? 'dropped' : 'kept',
    });
  });

/**
 * A notice's wake has the notice in its system prompt, as Macro's own
 * instruction: read from the state, where it is pending until its wake has
 * run, since the event carries no text.
 */
export const showNotice: Section<Pick<Needs, 'broadcast'>> = async (
  { wake, add },
  { broadcast }
) => {
  if (wake.event.name !== macroNoticeEvent) return;
  const woken = NoticeWake.safeParse(wake.event.payload);
  if (!woken.success) return;
  const { state } = await broadcast.store.change((state) => ({ state }));
  const notice = state.pending.find(({ id }) => id === woken.data.noticeId);
  if (notice !== undefined) add(noticeSection(notice));
};

export const broadcastHandlers = (
  sources: ReturnType<typeof broadcastSources>,
  notices: Source<NoticeWake>,
  boot: { readonly sources: { readonly started: Source<Started> } }
) =>
  behavior<Needs>()
    .use(sources)
    .source({ [macroNoticeEvent]: notices, started: boot.sources.started })
    .on((sources) => sources.broadcasts, handlePull)
    .on((sources) => sources.started, resumeAtBoot)
    .on((sources) => sources[macroNoticeEvent], wakeForNotice);
