import { expect, test } from 'bun:test';
import { type Socket, stayOnline } from '../presence.ts';

/**
 * Presence over fake sockets, a fake clock and a fake scheduler: each
 * `flap(lasted)` opens the latest socket, lets `lasted` ms pass and closes
 * it, then runs the reconnect presence scheduled. `waits` are the delays it
 * asked for.
 */
const presence = () => {
  let clock = 0;
  const waits: number[] = [];
  const sockets: { open: () => void; close: () => void }[] = [];
  let reconnect = () => {};
  stayOnline({
    open: (): Socket => {
      const handlers = {
        open: () => {},
        close: (_c: number, _r: string) => {},
      };
      sockets.push({
        open: () => handlers.open(),
        close: () => handlers.close(1008, 'refused'),
      });
      return {
        send: () => {},
        isOpen: () => true,
        onOpen: (handle) => {
          handlers.open = handle;
        },
        onClose: (handle) => {
          handlers.close = handle;
        },
      };
    },
    log: () => {},
    schedule: (run, after) => {
      waits.push(after);
      reconnect = run;
    },
    now: () => clock,
  });
  return {
    waits,
    flap: (lasted: number) => {
      const socket = sockets.at(-1);
      socket?.open();
      clock += lasted;
      socket?.close();
      reconnect();
    },
  };
};

test('keeps doubling the wait when each connection drops at once', () => {
  const { waits, flap } = presence();
  for (let drop = 0; drop < 5; drop++) flap(0);
  expect(waits).toEqual([1_000, 2_000, 4_000, 8_000, 16_000]);
});

test('starts the wait over after a connection that lasted a minute', () => {
  const { waits, flap } = presence();
  flap(0);
  flap(59_999);
  flap(60_000);
  flap(0);
  expect(waits).toEqual([1_000, 2_000, 1_000, 2_000]);
});
