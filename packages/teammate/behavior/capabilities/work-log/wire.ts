/**
 * The harness's work log route (`POST /brain/teammate/work-log`, `write_work_log`
 * in `services/agent_harness_service/src/teammates.rs`), reached through the
 * agent's relay. The wake the row belongs to rides in the wake header.
 */
import { z } from 'zod';
import {
  askHarness,
  failure,
  type HarnessPorts,
} from '../../context/harness.ts';
import type { Log } from '../../context/log.ts';
import type { Challenge } from '../captcha/detect.ts';
import type { SolveCaptchaResult } from '../captcha/index.ts';
import type { NoteTask } from './context.ts';

/** The relay's path to the route. */
export const workLogRoute = 'brain/teammate/work-log';

/** The log stream a failed write is recorded in. */
export const workLogStream = 'work-log';

/**
 * The entity types a row may link, as Macro names them (`EntityType` in
 * `crates/types/models/entity_kind`, snake_case): the ones a teammate makes or changes.
 */
export type EntityType =
  | 'document'
  | 'channel'
  | 'chat'
  | 'email_thread'
  | 'project'
  | 'call';

/** An entity a row touched (`EntityLink` in `crates/ai/teammates/teammate_work_log`). */
export type Entity = {
  readonly entityType: EntityType;
  readonly entityId: string;
};

/**
 * The most JSON bytes a row's detail may take (`MAX_DETAIL_BYTES` in
 * `crates/ai/teammates/teammate_work_log`); the harness refuses more.
 */
export const maxDetailBytes = 2048;

/** A landing's tests (`TestsRun` in `crates/ai/teammates/teammate_work_log`). */
export type TestsRun = {
  readonly sha: string;
  readonly outcome: 'passed' | 'failed' | 'untested';
  readonly pass: number;
  readonly fail: number;
  readonly skip: number;
  readonly failing: readonly string[];
  readonly reason?: string;
};

/**
 * What the runtime's code saw, never the model: a CAPTCHA met, a site signed
 * in to, or a landing's tests.
 */
export type Seen =
  | {
      readonly kind: 'captcha';
      readonly summary: string;
      readonly detail: {
        readonly challenge: Challenge['kind'];
        readonly outcome: SolveCaptchaResult['outcome'];
      };
    }
  | {
      readonly kind: 'signIn';
      readonly summary: string;
      readonly detail: { readonly item: string };
    }
  | {
      readonly kind: 'tests';
      readonly summary: string;
      readonly detail: TestsRun;
    };

/**
 * A row the runtime writes: a note, or what its code saw (`WorkLogBody` and
 * `RuntimeKind` in `teammates.rs`, camelCase). Each kind's detail is its own.
 */
export type WorkLogRow = {
  readonly id: string;
  readonly taskId?: string;
  readonly entities: readonly Entity[];
} & ({ readonly kind: 'note'; readonly summary: string } | Seen);

/** The route's answer: `{ "written": bool }`, false for an id it already had. */
export const WriteAnswer = z.object({ written: z.boolean() });

/** What a write came to. */
export type Written =
  | { readonly outcome: 'written' }
  | { readonly outcome: 'replayed' }
  /** Refused: the harness's status and its reason (which link it can't see). */
  | {
      readonly outcome: 'refused';
      readonly status: number;
      readonly reason?: string;
    }
  | { readonly outcome: 'unreachable'; readonly error: string }
  | { readonly outcome: 'malformed' };

/** The ports a write needs: the relay, spans, and the log a failure goes to. */
export type WorkLogWire = HarnessPorts & { readonly log: Pick<Log, 'event'> };

/**
 * Write `row` in the wake `wakeId` names, when one does. A failure is logged
 * (`work-log` stream) and answered as a value. `taskSource` says where a
 * note's task came from (`NoteTask` in `context.ts`), for the span and log.
 */
export const writeWorkLog = (
  ports: WorkLogWire,
  row: WorkLogRow,
  wakeId: string | undefined,
  taskSource?: NoteTask['source']
): Promise<Written> =>
  ports.trace('agent.work_log.write', async (span) => {
    span.set('agent.work_log.kind', row.kind);
    span.set('agent.work_log.id', row.id);
    if (taskSource !== undefined)
      span.set('agent.work_log.task_source', taskSource);
    const answer = await askHarness(ports, workLogRoute, WriteAnswer, {
      body: row,
      wakeId,
    });
    if (answer.outcome !== 'answered') {
      const failed = failure(answer);
      for (const [key, value] of Object.entries(failed))
        span.set(`agent.work_log.${key}`, value);
      await ports.log.event(workLogStream, {
        work_log_write: row.kind,
        id: row.id,
        ...(taskSource === undefined ? {} : { task_source: taskSource }),
        ...failed,
      });
      return answer;
    }
    const written: Written = answer.value.written
      ? { outcome: 'written' }
      : { outcome: 'replayed' };
    span.set('agent.work_log.outcome', written.outcome);
    return written;
  });
