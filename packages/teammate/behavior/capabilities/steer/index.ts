/**
 * Steer: what reaches a run already working. A running task can't be
 * stopped and started again to tell it something, so it is left a note,
 * shown to it after its next tool call or read by a script it runs with
 * `checkMessages`. A reply run passes a message about a running task on
 * with `steerJob`.
 */

import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { match } from 'ts-pattern';
import { passthrough, type Trace } from '../../agent/claude.ts';
import { fill } from '../../prompt/fill.ts';
import type { ControlEvent } from '../screen/control.ts';
import checkedText from './checked.md' with { type: 'text' };
import { spans } from './config.ts';
import type { SteerPorts } from './context.ts';
import controlNoteText from './control-note.md' with { type: 'text' };
import controlReturnedText from './control-returned.md' with { type: 'text' };
import controlSomeoneText from './control-someone.md' with { type: 'text' };
import controlTakenText from './control-taken.md' with { type: 'text' };
import jobText from './job.md' with { type: 'text' };
import jobsText from './jobs.md' with { type: 'text' };
import noneText from './none.md' with { type: 'text' };
import type { Note } from './notes.ts';
import orphanedLabel from './orphaned-label.md' with { type: 'text' };
import orphanedTask from './orphaned-task.md' with { type: 'text' };
import type { Job, Running } from './running.ts';
import steeredText from './steered.md' with { type: 'text' };

export type SteerNeeds = {
  readonly steer: SteerPorts;
  readonly trace?: Trace;
};

/** The tasks running now, as a prompt section; undefined when none is. */
export const jobsSection = (
  running: readonly Running[]
): string | undefined => {
  const jobs = running.flatMap(({ job, startedAt }) =>
    job === undefined
      ? []
      : [
          fill(jobText, {
            taskId: job.taskId,
            label: job.label,
            since: startedAt,
          }),
        ]
  );
  return jobs.length === 0
    ? undefined
    : fill(jobsText, { jobs: jobs.join('\n') });
};

/** The note a passed-on message becomes. */
export const steeredNote = (text: string): string =>
  fill(steeredText, { text });

/**
 * Shows you the messages that reached you since this run started, or since
 * you last checked: each only once. Your tool calls already show them after
 * each call; call this between the steps of a long script, and change course
 * if one asks you to. Only works inside a run.
 */
export const checkMessages = async ({ steer }: SteerNeeds): Promise<string> => {
  const wakeId = steer.wakeId();
  if (wakeId === undefined)
    throw new Error('checkMessages: only a script a run started has messages');
  const shown = await steer.deliver(wakeId, 'script');
  return shown === undefined ? fill(checkedText) : shown.text;
};

/**
 * Passes a message on to a task that is running now (its id from "Tasks
 * running now"), which is shown it after its next step. `text` stands
 * alone: who said what, quoted. Returns `running: false` if that task isn't
 * running (it hasn't started, or it has ended): then answer yourself, or
 * hand it a new task.
 */
export const steerJob = async (
  { steer, trace = passthrough }: SteerNeeds,
  asked: { readonly taskId: string; readonly text: string }
): Promise<
  | { readonly running: true; readonly noteId: string }
  | { readonly running: false }
> => {
  if (asked.taskId.trim() === '') throw new Error('taskId: empty');
  if (asked.text.trim() === '') throw new Error('text: empty');
  return trace(spans.add, async (span) => {
    span.set('agent.task_id', asked.taskId);
    span.set('agent.note.kind', 'message');
    span.set('agent.note.via', 'steerJob');
    const job = await steer.running.job(asked.taskId);
    span.set('agent.note.running', job !== undefined);
    if (job === undefined) return { running: false };
    span.set('agent.wake_id', job.wakeId);
    const traceparent = span.traceparent();
    const note = await steer.notes.add(asked.taskId, {
      kind: 'message',
      text: steeredNote(asked.text),
      ...(traceparent === undefined ? {} : { traceparent }),
    });
    span.set('agent.note.id', note.id);
    return { running: true, noteId: note.id };
  });
};

/** The tasks running now, as text: "None." if there is none. */
export const runningJobs = async ({ steer }: SteerNeeds): Promise<string> =>
  jobsSection(await steer.running.all()) ?? fill(noneText);

/** The task that answers messages a task's run ended without reading. */
export const orphanedWork = (
  job: Job,
  notes: readonly Note[]
): { readonly task: string; readonly label: string } => ({
  task: fill(orphanedTask, {
    label: job.label,
    taskId: job.taskId,
    notes: notes.map(({ text }) => text).join('\n\n'),
  }),
  label: fill(orphanedLabel, { label: job.label }),
});

/** A take-over or hand-back of the computer, as the job holding it is told. */
export const controlNote = (event: ControlEvent): string => {
  const driver = event.driver.name ?? fill(controlSomeoneText);
  return match(event)
    .with({ kind: 'controlTaken' }, ({ at }) =>
      fill(controlTakenText, { driver, at })
    )
    .with({ kind: 'controlReturned' }, ({ at, note }) => {
      const left = note?.trim();
      return fill(controlReturnedText, {
        driver,
        at,
        note:
          left === undefined || left === ''
            ? ''
            : fill(controlNoteText, { note: left }),
      });
    })
    .exhaustive();
};

export const steerModule = module({
  name: 'steer',
  summary:
    'Reach a run that is already working: pass a message on to a running task, or check for messages in a long script.',
  file: import.meta.path,
  functions: { checkMessages, steerJob, runningJobs },
});

export const steerCapabilities = behavior<SteerNeeds>().capability(steerModule);
