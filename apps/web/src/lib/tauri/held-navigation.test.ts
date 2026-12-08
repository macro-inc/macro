import { expect, it, vi } from 'vitest';
import { holdNavigation, releaseHeldNavigation } from './held-navigation';

type NavigateHandler = (event: { payload: unknown }) => void;

const bridge = vi.hoisted(() => ({
  handlers: new Set<NavigateHandler>(),
}));
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (_event: string, handler: NavigateHandler) => {
    bridge.handlers.add(handler);
    return () => bridge.handlers.delete(handler);
  },
}));

function open(path: string) {
  for (const handler of bridge.handlers)
    handler({ payload: { path, query: '' } });
}

it('keeps the latest link opened while held, and stops listening on release', async () => {
  expect(await releaseHeldNavigation()).toBeUndefined();
  holdNavigation();
  holdNavigation();
  await vi.waitFor(() => expect(bridge.handlers.size).toBe(1));
  open('/app/channel/first');
  open('/app/channel/second');
  expect(await releaseHeldNavigation()).toEqual({
    path: '/app/channel/second',
    query: '',
  });
  expect(bridge.handlers.size).toBe(0);
  expect(await releaseHeldNavigation()).toBeUndefined();
});
