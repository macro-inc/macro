/**
 * Work log: what you did, for the Activity tab of your DM. You write a note
 * when you finish a piece of work; your code writes the CAPTCHAs you met and
 * the sites you signed in to. Macro measures your time; the log never does.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { WorkLogContext, WorkLogPorts } from './context.ts';
import { type Entity, type Seen, type Written, writeWorkLog } from './wire.ts';

type Needs = Pick<WorkLogContext, 'workLog'>;

/** Longest summary, in characters. */
const SUMMARY_MAX = 2000;
/** Most entities one row links. */
const ENTITIES_MAX = 20;

/**
 * Logs what you just did, once per finished piece of work: `summary` in one
 * or two plain sentences, `taskId` the Macro task it was for (in a task's
 * run, its task id stands for that task's Macro task), and `entities` what
 * you made or changed (`{ entityType: 'document', entityId }`; types are
 * `document`, `channel`, `chat`, `email_thread`, `project`, `call`).
 * Everything you link must be something you can open. A refused row comes
 * back with the harness's `reason`: when it names a link or the task you
 * can't open, drop or fix that one and write it once more. The log is a
 * record, not the work: never let a refused row hold up or fail the work.
 */
export const logWork = async (
  { workLog }: Needs,
  input: {
    readonly summary: string;
    readonly taskId?: string;
    readonly entities?: readonly Entity[];
  }
): Promise<Written> => {
  const summary = input.summary.trim();
  const { entities = [] } = input;
  if (summary.length === 0 || summary.length > SUMMARY_MAX)
    throw new Error(`a summary is 1 to ${SUMMARY_MAX} characters`);
  if (input.taskId === '') throw new Error('a taskId is not empty');
  if (entities.length > ENTITIES_MAX)
    throw new Error(`a row links at most ${ENTITIES_MAX} entities`);
  if (entities.some(({ entityId }) => entityId === ''))
    throw new Error('an entityId is not empty');
  const task =
    input.taskId === undefined
      ? undefined
      : await workLog.macroTask(input.taskId);
  return writeWorkLog(
    workLog,
    {
      id: workLog.id(),
      kind: 'note',
      summary,
      ...(task !== undefined && 'taskId' in task
        ? { taskId: task.taskId }
        : {}),
      entities,
    },
    workLog.wakeId(),
    task?.source
  );
};

/**
 * A row the runtime's code writes about what it saw, never the model. It
 * never throws and never holds up the work: a failure is logged by
 * `writeWorkLog` and answered as a value.
 */
export const logSeen = (ports: WorkLogPorts, row: Seen): Promise<Written> =>
  writeWorkLog(ports, { ...row, id: ports.id(), entities: [] }, ports.wakeId());

export const workLogModule = module({
  name: 'workLog',
  summary:
    'Log what you did, for your owner and team to see in the Activity tab of your DM.',
  file: import.meta.path,
  functions: { logWork },
});

export const workLogCapabilities =
  behavior<WorkLogContext>().capability(workLogModule);
