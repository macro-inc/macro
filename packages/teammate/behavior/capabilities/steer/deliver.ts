/**
 * Showing a running wake its job's notes: taken once, rendered as one text,
 * and recorded on a span in the trace of whoever left the first one, so a
 * message and the moment its job saw it are one trace. A wake that isn't a
 * job's run has none.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { passthrough, type Trace } from '../../agent/claude.ts';
import { fill } from '../../prompt/fill.ts';
import { spans } from './config.ts';
import noteText from './note.md' with { type: 'text' };
import notesText from './notes.md' with { type: 'text' };
import type { Note, Notes } from './notes.ts';
import type { RunningWakes } from './running.ts';

/** The notes as the wake reads them, oldest first. */
export const renderNotes = (taken: readonly Note[]): string =>
  fill(notesText, {
    notes: taken
      .map(({ id, kind, at, text }) => fill(noteText, { id, kind, at, text }))
      .join('\n\n'),
  });

/** Where a wake was shown its notes: after a tool call, or in a script. */
export type DeliveryPath = 'hook' | 'script';

/** Takes the notes of the job this wake runs and renders them; undefined when there are none. */
export const deliverNotes =
  ({
    notes,
    running,
    clock,
    trace = passthrough,
  }: {
    readonly notes: Pick<Notes, 'take'>;
    readonly running: Pick<RunningWakes, 'get'>;
    readonly clock: Clock;
    readonly trace?: Trace;
  }) =>
  async (
    wakeId: string,
    path: DeliveryPath
  ): Promise<
    { readonly text: string; readonly notes: readonly Note[] } | undefined
  > => {
    const job = (await running.get(wakeId))?.job;
    if (job === undefined) return undefined;
    const taken = await notes.take(job.taskId);
    if (taken.length === 0) return undefined;
    const now = clock.now();
    const oldest = taken[0];
    return trace(
      spans.deliver,
      async (span) => {
        span.set('agent.wake_id', wakeId);
        span.set('agent.task_id', job.taskId);
        span.set('agent.note.count', taken.length);
        span.set('agent.note.path', path);
        span.set(
          'agent.note.kinds',
          [...new Set(taken.map(({ kind }) => kind))].sort().join(',')
        );
        if (oldest !== undefined)
          span.set(
            'agent.note.wait_ms',
            Math.round(
              now.since(Temporal.Instant.from(oldest.at)).total('milliseconds')
            )
          );
        return { text: renderNotes(taken), notes: taken };
      },
      oldest?.traceparent
    );
  };
