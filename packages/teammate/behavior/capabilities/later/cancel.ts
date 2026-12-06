/**
 * Calling a job off (`cancelJob`). The agent's process runs every job, so
 * it decides and does the cancel (`cancelHere`): a job with no run going is
 * cancelled at once; a running one is marked cancelled on its digest, its
 * wake is stopped through the stop its brain registered (`WakeStops`, the
 * Pi brain's `stop('cancelled')`), and the runner settles it cancelled from
 * the digest as the wake ends (`events/handlers/later.ts`). A wake that
 * hasn't registered its stop yet checks the digest once it has, and ends
 * before its prompt. A script's or a call's process sends its cancel to the
 * agent's over the relay (`/local/jobs/cancel`), as a script's git reaches
 * the remote.
 */
import { errorMessage } from '@macro-inc/muppet/core/error';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { match } from 'ts-pattern';
import { z } from 'zod';
import type { Trace } from '../../agent/trace.ts';
import type { WakeStops } from '../../agent/wake.ts';
import type { JobRun } from '../../events/handlers/later.ts';
import { fill } from '../../prompt/fill.ts';
import {
  type Cancel,
  CancelledBy,
  type CancelReason,
  cancelAsked,
  cancelled,
  type Digest,
  finished,
} from '../jobs/digest.ts';
import type { JobStore } from '../jobs/store.ts';
import type { RunningWakes } from '../steer/running.ts';
import cancelledText from './cancelled.md' with { type: 'text' };
import byAgentText from './cancelled-by-agent.md' with { type: 'text' };
import byCallText from './cancelled-by-call.md' with { type: 'text' };
import byOwnerText from './cancelled-by-owner.md' with { type: 'text' };
import whyText from './cancelled-why.md' with { type: 'text' };

/**
 * What a cancel came to. Every answer but `alreadyFinished` leaves the job
 * cancelled for good; the answer says what became of its run:
 *
 * - `cancelled`: a wake was running it, and has ended.
 * - `stopping`: a wake was running it and was told to stop, but hadn't
 *   ended within `cancelWaitMs` (or it is the caller's own wake): it ends
 *   cancelled once it stops.
 * - `notRunning`: no wake was running it (queued, waiting on a person,
 *   paused for credits, or a run a restart cut off): it never will.
 * - `alreadyFinished`: it was done, failed or cancelled already, or its run
 *   finished on its own while the cancel was on its way; nothing changed.
 */
export type CancelStatus =
  | 'cancelled'
  | 'stopping'
  | 'notRunning'
  | 'alreadyFinished';

/** A cancel as the agent's process gets it: the job, why, and the wake asking, if one is. */
export type CancelAsk = {
  readonly taskId: string;
  readonly reason: CancelReason;
  readonly wakeId?: string;
};

/** Calls a job off, in whichever process this is: `LaterContext.cancels`. */
export type CancelJob = (ask: {
  readonly taskId: string;
  readonly reason: CancelReason;
}) => Promise<{ readonly status: CancelStatus }>;

/** How long a cancel waits for a running job's wake to end before it answers `stopping`. */
export const cancelWaitMs = 10_000;

/** The longest `note`, in characters. */
export const noteMax = 200;

/** The name the agent's process serves cancels under (`/local/jobs`). */
export const routeName = 'jobs';
const cancelPath = 'cancel';
const traceparentHeader = 'traceparent';
const cancelSpan = 'agent.job.cancel';
const relaySpan = 'agent.job.cancel.relay';

/**
 * The reason as it is kept: its note trimmed and checked. A call's cancel
 * names who on the call asked; a note is never empty or longer than
 * `noteMax`.
 */
export const checkedReason = (reason: CancelReason): CancelReason => {
  const note = reason.note?.trim();
  if (note === '') throw new Error('reason.note: empty');
  if (note !== undefined && note.length > noteMax)
    throw new Error(`reason.note: at most ${noteMax} characters`);
  if (reason.by === 'call' && note === undefined)
    throw new Error(
      'reason.note: required with by "call": who on the call asked, by name'
    );
  return { by: reason.by, ...(note === undefined ? {} : { note }) };
};

/** The work log's line for a job that ended cancelled: what stopped, and who stopped it. */
export const cancelledLine = (
  label: string,
  { by, note }: Pick<Cancel, 'by' | 'note'>
): string => {
  const who = match(by)
    .with('owner', () => fill(byOwnerText))
    .with('agent', () => fill(byAgentText))
    .with('call', () => fill(byCallText, { name: note ?? '' }))
    .exhaustive();
  const why =
    by === 'call' || note === undefined ? '' : fill(whyText, { note });
  return fill(cancelledText, { label, who, why });
};

/** What the agent's process cancels with: the jobs, its runs, and who is running what. */
export type CancelPorts = {
  readonly jobs: Pick<JobStore, 'change' | 'read'>;
  /** The runs going in this process, by job id (the runner's pool). */
  readonly running: ReadonlyMap<string, Pick<JobRun, 'over'>>;
  readonly clock: Pick<Clock, 'now' | 'sleep'>;
  readonly trace: Trace;
  /** Which wake runs which job. */
  readonly wakes: Pick<RunningWakes, 'job'>;
  /** The stops the running wakes registered. */
  readonly stops: Pick<WakeStops, 'stop'>;
  /** Writes the work log's line for a job that ended cancelled. Never throws. */
  readonly logCancelled: (job: Digest) => Promise<void>;
};

/** What the job was when the cancel reached it. */
type Found = 'finished' | 'idle' | 'running';

/**
 * Calls a job off in the agent's process (see `CancelStatus`). A running
 * job's wake is stopped, and the cancel waits up to `cancelWaitMs` for it to
 * end. The job's own wake calling itself off can't wait for itself (its
 * script waits on this answer), so it is answered `stopping` as soon as
 * the abort is sent. Asking again is safe: the first reason stands.
 */
export const cancelHere = (
  ports: CancelPorts,
  ask: CancelAsk,
  parent?: string
): Promise<{ readonly status: CancelStatus }> =>
  ports.trace(
    cancelSpan,
    async (span) => {
      const { jobs, clock } = ports;
      const { taskId, wakeId } = ask;
      span.set('agent.task_id', taskId);
      span.set('agent.job.cancel_by', ask.reason.by);
      const reason = checkedReason(ask.reason);
      const started = clock.now();
      const run = ports.running.get(taskId);
      const seen: { found?: Found } = {};
      const after = await jobs.change(taskId, (now) => {
        if (now === undefined) throw new Error(`taskId: no task ${taskId}`);
        if (finished(now)) {
          seen.found = 'finished';
          return undefined;
        }
        // Running here: its run ends it, cancelled, once its wake stops.
        if (now.status === 'running' && run !== undefined) {
          seen.found = 'running';
          return cancelAsked(now, reason, clock.now());
        }
        seen.found = 'idle';
        return cancelled(now, reason, clock.now());
      });
      const found = seen.found;
      if (found === undefined || after === undefined)
        throw new Error(`taskId: no task ${taskId}`);
      const status = await match(found)
        .with('finished', async (): Promise<CancelStatus> => 'alreadyFinished')
        .with('idle', async (): Promise<CancelStatus> => {
          await ports.logCancelled(after);
          return 'notRunning';
        })
        .with('running', async (): Promise<CancelStatus> => {
          if (run === undefined) throw new Error(`job ${taskId}: no run`);
          const wake = await ports.wakes.job(taskId);
          const self = wakeId !== undefined && wake?.wakeId === wakeId;
          // A wake not yet registered reads the cancel on the digest once it
          // is, and ends before its prompt.
          const reached = wake !== undefined && ports.stops.stop(wake.wakeId);
          span.set('agent.job.cancel_self', self);
          span.set('agent.job.cancel_reached', reached);
          if (self) return 'stopping';
          const ended = await Promise.race([
            run.over.then(() => true),
            clock.sleep(cancelWaitMs).then(() => false),
          ]);
          if (!ended) return 'stopping';
          const settled = await jobs.read(taskId);
          return settled?.status === 'cancelled'
            ? 'cancelled'
            : 'alreadyFinished';
        })
        .exhaustive();
      span.set('agent.job.cancel_outcome', status);
      span.set(
        'agent.job.cancel_wait_ms',
        Math.round(clock.now().since(started).total('milliseconds'))
      );
      return { status };
    },
    parent
  );

const AskSchema = z.object({
  taskId: z.string().min(1),
  reason: z.object({
    by: CancelledBy,
    note: z.string().max(noteMax).optional(),
  }),
  wakeId: z.string().optional(),
});

const StatusSchema = z.enum([
  'cancelled',
  'stopping',
  'notRunning',
  'alreadyFinished',
]);

const AnswerSchema = z.discriminatedUnion('ok', [
  z.object({ ok: z.literal(true), status: StatusSchema }),
  z.object({ ok: z.literal(false), error: z.string() }),
]);

const json = (status: number, body: z.input<typeof AnswerSchema>): Response =>
  Response.json(body, { status });

/** The agent's side: cancels a job for a script's or a call's process, at `/local/jobs/cancel`. */
export const cancelHandler =
  (
    cancel: (
      ask: CancelAsk,
      parent: string | undefined
    ) => Promise<{ readonly status: CancelStatus }>
  ) =>
  async (request: Request): Promise<Response> => {
    const path = new URL(request.url).pathname.split('/').slice(3).join('/');
    if (path !== cancelPath)
      return json(404, { ok: false, error: 'no such jobs route' });
    if (request.method !== 'POST')
      return json(405, { ok: false, error: 'a cancel takes POST' });
    const parsed = AskSchema.safeParse(
      await request.json().catch(() => undefined)
    );
    if (!parsed.success)
      return json(400, {
        ok: false,
        error: `not a cancel: ${parsed.error.message}`,
      });
    try {
      const { status } = await cancel(
        parsed.data,
        request.headers.get(traceparentHeader) ?? undefined
      );
      return json(200, { ok: true, status });
    } catch (error) {
      return json(400, { ok: false, error: errorMessage(error) });
    }
  };

/** The script's side: sends the cancel to the agent's process, which owns the job's run. */
export const relayedCancel =
  ({
    relay,
    keyHeader,
    send,
    trace,
    wakeId,
  }: {
    readonly relay: () => Promise<{
      readonly url: string;
      readonly token: string;
    }>;
    /** The header the relay's capability travels in. */
    readonly keyHeader: string;
    readonly send: (request: Request) => Promise<Response>;
    readonly trace: Trace;
    /** The wake this process runs in, if it is a wake's script. */
    readonly wakeId: () => string | undefined;
  }): CancelJob =>
  ({ taskId, reason }) =>
    trace(relaySpan, async (span) => {
      span.set('agent.task_id', taskId);
      span.set('agent.job.cancel_by', reason.by);
      const { url, token } = await relay();
      const parent = span.traceparent();
      const wake = wakeId();
      const response = await send(
        new Request(`${url}/local/${routeName}/${cancelPath}`, {
          method: 'POST',
          headers: {
            'content-type': 'application/json',
            [keyHeader]: token,
            ...(parent === undefined ? {} : { [traceparentHeader]: parent }),
          },
          body: JSON.stringify({
            taskId,
            reason: checkedReason(reason),
            ...(wake === undefined ? {} : { wakeId: wake }),
          }),
        })
      );
      const answer = AnswerSchema.safeParse(
        await response.json().catch(() => undefined)
      );
      if (!answer.success)
        throw new Error(
          `your agent's process didn't answer the cancel (HTTP ${response.status})`
        );
      if (!answer.data.ok) throw new Error(answer.data.error);
      span.set('agent.job.cancel_outcome', answer.data.status);
      return { status: answer.data.status };
    });
