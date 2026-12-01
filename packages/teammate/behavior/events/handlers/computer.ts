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
  readonly wake: (request: string) => Promise<unknown>;
};

/**
 * A computer event from the harness: every run working now is told, as a
 * note. A hand-back that carries a note from the person, when nothing is
 * running to tell, wakes the agent with it: it is an instruction. An event
 * delivered again (its acknowledgement was lost) is skipped.
 */
export const handleComputerEvent = () => {
  const seen: string[] = [];
  return async ({ id, event: raw }: PulledEvent, context: Waking) => {
    if (seen.includes(id)) return;
    seen.push(id);
    if (seen.length > remembered) seen.shift();
    const parsed = ComputerEvent.safeParse(raw);
    if (!parsed.success) {
      await context.log.event(logStream, { id, unknown: raw.name });
      return;
    }
    const event = parsed.data;
    await context.trace(spans.event, async (span) => {
      span.set('agent.computer.event_id', id);
      span.set('agent.computer.event', event.name);
      const traceparent = span.traceparent();
      const { told, failed } = await tellRunning(context.steer, event, {
        ...(traceparent === undefined ? {} : { traceparent }),
      });
      span.set('agent.computer.told', told);
      if (failed > 0) span.set('agent.computer.not_told', failed);
      await context.log.event(logStream, { id, name: event.name, told });
      const note =
        event.name === 'computer.screen.handBack' ? event.note : undefined;
      const woke =
        told === 0 && note !== undefined && note !== null && note.trim() !== '';
      span.set('agent.computer.woke', woke);
      // Detached, so the next event isn't held behind a whole run.
      if (woke)
        void trackMaintenanceTask(() =>
          context
            .wake(handedBackRequest(event))
            .catch((error: unknown) =>
              context.log.event(logStream, { id, wake_error: String(error) })
            )
        );
    });
  };
};

export const computerHandlers = (sources: ReturnType<typeof computerSources>) =>
  behavior<Needs>()
    .use(sources)
    .on((sources) => sources.computerEvents, handleComputerEvent());
