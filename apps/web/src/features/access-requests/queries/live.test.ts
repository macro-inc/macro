import { createRoot } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';

type Message = { type: string; data: unknown };
const mocks = vi.hoisted(() => ({
  handlers: [] as Array<(message: Message) => void>,
  refresh: vi.fn(async (_entity: unknown) => {}),
}));
vi.mock('@service-connection/websocket', () => ({
  createConnectionWebsocketEffect: (handler: (message: Message) => void) =>
    mocks.handlers.push(handler),
  parseWebsocketPayload: (_type: string, data: unknown) => data,
}));
vi.mock('@queries/access-requests/requests', () => ({
  refreshAfterAccessRequestsChanged: mocks.refresh,
}));

import { useAccessRequestInvalidations } from './live';

const ID = '0198a805-3e22-75b2-97eb-d9c6b91accb0';

beforeEach(() => {
  mocks.handlers.length = 0;
  mocks.refresh.mockClear();
  createRoot(() => useAccessRequestInvalidations());
});

const push = (message: Message) => {
  for (const handler of mocks.handlers) handler(message);
};

it('refreshes the entity an access_requests_changed push names', () => {
  push({
    type: 'access_requests_changed',
    data: { entityType: 'document', entityId: ID },
  });
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
    entityType: 'document',
    entityId: ID,
  });
});

it('ignores other pushes and malformed payloads', () => {
  push({
    type: 'notification',
    data: { entityType: 'document', entityId: ID },
  });
  push({ type: 'access_requests_changed', data: { entityId: ID } });
  push({
    type: 'access_requests_changed',
    data: { entityType: 'document', entityId: 'not-an-id' },
  });
  expect(mocks.refresh).not.toHaveBeenCalled();
});
