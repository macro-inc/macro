/**
 * Telling the runs working now what happened to the computer: each running
 * wake but `except` (the one that caused it) is left a note, shown after its
 * next tool call. Never throws: a run that can't be told is counted, and a
 * computer event is never lost to it.
 */
import type { SteerPorts } from '../steer/context.ts';
import { type ComputerEvent, renderEvent } from './events.ts';

export type Told = { readonly told: number; readonly failed: number };

export const tellRunning = async (
  steer: Pick<SteerPorts, 'running' | 'notes'>,
  event: ComputerEvent,
  {
    except,
    traceparent,
  }: { readonly except?: string; readonly traceparent?: string } = {}
): Promise<Told> => {
  const text = renderEvent(event);
  let told = 0;
  let failed = 0;
  const running = await steer.running.all().catch(() => undefined);
  if (running === undefined) return { told, failed: 1 };
  for (const { wakeId } of running) {
    if (wakeId === except) continue;
    try {
      await steer.notes.add(wakeId, {
        kind: 'computer',
        text,
        ...(traceparent === undefined ? {} : { traceparent }),
      });
      told += 1;
    } catch {
      failed += 1;
    }
  }
  return { told, failed };
};
