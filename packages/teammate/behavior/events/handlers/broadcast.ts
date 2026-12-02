import type { Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Started } from '@macro-inc/muppet/utilities/boot';
import {
  atBoot,
  type Delivery,
  decide,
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

/** Hands notices to their wakes without waiting, so a stop that comes next is handled at once. */
const wakeAll = (
  broadcast: Pick<BroadcastPorts, 'wake'>,
  notices: readonly Notice[]
): void => {
  for (const notice of notices)
    void trackMaintenanceTask(() => broadcast.wake(notice));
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
  wakeAll(broadcast, followed.wake);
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
  { broadcast }: Pick<Needs, 'broadcast'>
): Promise<void> => {
  const { state } = await broadcast.store.change((state) => ({ state }));
  broadcast.stop.set(state.stopped);
  wakeAll(broadcast, atBoot(state));
};

type Waking = Pick<Base, 'trace'> & {
  readonly broadcast: Pick<BroadcastPorts, 'store' | 'stop'>;
  readonly wake: (request: string) => Promise<Woke>;
};

/**
 * A notice's wake: the agent reads it now, as a request from Macro staff.
 * Once it has run, done or failed, it is no longer pending; one that
 * failed because of a stop stays pending, and is woken after the resume.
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
    // A stop that refused it, or that landed while it ran, keeps it for the resume.
    if (
      woke.kind === 'failed' &&
      (stopRefused(woke.error) || context.broadcast.stop.stopped())
    )
      return;
    await context.broadcast.store.change((state) => ({
      state: read(state, notice.noticeId),
    }));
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
