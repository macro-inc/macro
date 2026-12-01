import type { Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { logStream, spans } from '../../capabilities/computer/config.ts';
import {
  ComputerEvent,
  renderEvent,
} from '../../capabilities/computer/events.ts';
import handedBackWake from '../../capabilities/computer/handed-back-wake.md' with {
  type: 'text',
};
import { tellRunning } from '../../capabilities/computer/notify.ts';
import type { SteerPorts } from '../../capabilities/steer/context.ts';
import type { Base } from '../../context/index.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import { fill } from '../../prompt/fill.ts';
import type { computerSources, PulledEvent } from '../sources/computer.ts';
import { recordOutcome } from './outcome.ts';

/** How many event ids are remembered, to skip one delivered again. */
const remembered = 200;

/** The request a hand-back with a note wakes the agent with, when nothing is running to tell. */
export const handedBackRequest = (event: ComputerEvent): string =>
  fill(handedBackWake, { event: renderEvent(event) });

type Needs = Pick<Base, 'trace'> & {
  readonly log: Pick<Base['log'], 'event'>;
  readonly steer: SteerPorts;
};

type Waking = Needs & {
  readonly wake: (request: string) => Promise<Woke>;
};

/**
 * A computer event from the harness: every run working now is told, as a
 * note. A hand-back that carries a note from the person, when nothing is
 * running to tell, wakes the agent with it: it is an instruction. An event
 * delivered again (its acknowledgement was lost) is skipped.
 */
export const handleComputerEvent = () => {
  const seen: string[] = [];
  return async (
    { id, traceparent, event: raw }: PulledEvent,
    context: Waking
  ) => {
    if (seen.includes(id)) return;
    const parsed = ComputerEvent.safeParse(raw);
    if (!parsed.success) {
      await context.log.event(logStream, { id, unknown: raw.name });
      remember(seen, id);
      return;
    }
    const event = parsed.data;
    await context.trace(
      spans.event,
      async (span) => {
        span.set('agent.computer.event_id', id);
        span.set('agent.computer.event', event.name);
        const parent = span.traceparent();
        const { told, tasks, failed } = await tellRunning(
          context.steer,
          event,
          {
            ...(parent === undefined ? {} : { traceparent: parent }),
          }
        );
        span.set('agent.computer.told', told);
        span.set('agent.computer.told_tasks', tasks);
        if (failed > 0) span.set('agent.computer.not_told', failed);
        await context.log.event(logStream, { id, name: event.name, told });
        // Only a task's run can act on the computer: a reply run that was told ends soon.
        const note =
          event.name === 'computer.screen.handBack' ? event.note : undefined;
        const woke =
          tasks === 0 &&
          note !== undefined &&
          note !== null &&
          note.trim() !== '';
        span.set('agent.computer.woke', woke);
        // Detached, so the next event isn't held behind a whole run; the run is a span of its own.
        if (woke)
          void trackMaintenanceTask(() =>
            context.trace(
              spans.wake,
              async (wakeSpan) => {
                wakeSpan.set('agent.computer.event_id', id);
                const result = await context
                  .wake(handedBackRequest(event))
                  .catch(
                    (error: unknown): Woke => ({
                      kind: 'failed',
                      error: String(error),
                    })
                  );
                recordOutcome(wakeSpan, 'agent.computer.wake', result);
              },
              parent
            )
          );
      },
      traceparent
    );
    // Remembered only once handled: one whose handling failed comes back.
    remember(seen, id);
  };
};

const remember = (seen: string[], id: string): void => {
  seen.push(id);
  if (seen.length > remembered) seen.shift();
};

export const computerHandlers = (sources: ReturnType<typeof computerSources>) =>
  behavior<Needs>()
    .use(sources)
    .on((sources) => sources.computerEvents, handleComputerEvent());
