import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { describe, expect, it, vi } from 'vitest';
import { taskInputCases } from './task-input-cases.fixtures';
import { buildFlatTaskSoupInput, buildTaskSoupInput } from './task-query';

vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

describe('buildTaskSoupInput', () => {
  const cases = Object.entries(taskInputCases());

  it('sends the first page and input key each task list sent before', () => {
    expect(cases.length).toBeGreaterThan(100);
    for (const [name, options] of cases)
      expect(firstPageRecord(buildTaskSoupInput(options)), name).toEqual(
        recordedFirstPage(name)
      );
  });

  it('sends the flat page a scoped task search sent before', () => {
    for (const [name, options] of cases)
      expect(
        firstPageRecord(
          buildFlatTaskSoupInput({ ...options, nameContains: 'renewal' })
        ),
        name
      ).toEqual(recordedFirstPage(`${name}.scoped-search`));
  });
});
