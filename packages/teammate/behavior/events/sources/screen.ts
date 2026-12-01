import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { pollMs } from '../../capabilities/screen/config.ts';
import type { ScreenPorts } from '../../capabilities/screen/context.ts';
import {
  ackOf,
  type ControlEvent,
  nextEvent,
} from '../../capabilities/screen/control.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';

type Needs = {
  readonly screen: ScreenPorts;
  readonly clock: Pick<Clock, 'sleep'>;
};

/**
 * Take-overs as they happen. An event is acknowledged only once every
 * handler finished it (the source is read again only then), so one a restart
 * cut short is delivered again.
 */
async function* controls({
  screen,
  clock,
}: Needs): AsyncGenerator<ControlEvent> {
  await screen.announceGate();
  for (;;) {
    const event = nextEvent(await screen.observe(), await screen.acked());
    if (event === undefined) {
      await clock.sleep(pollMs);
      continue;
    }
    yield event;
    await screen.ack(ackOf(event));
  }
}

/**
 * Where take-overs come from: `computer`, a person taking control of the
 * agent's screen (`controlTaken`) and handing it back (`controlReturned`).
 * Replayable: worked out from files, so a later process delivers the same.
 */
export const screenSources = (context: Needs) =>
  behavior().source({
    computer: maintenanceSource(source(controls(context)), 'replayable'),
  });
