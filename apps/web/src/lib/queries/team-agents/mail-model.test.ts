import { expect, it } from 'vitest';
import { mailboxSetupPollMs, teamAgentMailbox } from './mail-model';

it('shows a row once when mail arriving between page reads pushes it onto the next page', () => {
  const mailbox = teamAgentMailbox([
    {
      user: {
        id: 'viewer',
        teamAgentMailbox: {
          id: 'agent',
          address: 'atlas@agents.test',
          notice: null,
          setup: {
            state: 'READY',
            reason: null,
            attempts: null,
            retryAt: null,
          },
          messages: {
            messages: [
              {
                id: 'agent:new',
                direction: 'INBOUND',
                from: 'a@example.test',
                to: ['atlas@agents.test'],
                subject: 'New',
                preview: 'new',
                at: '2026-12-02T10:00:00Z',
                injectionRisk: 'NONE',
                sendState: null,
                sendAt: null,
              },
              {
                id: 'agent:queued',
                direction: 'OUTBOUND',
                from: 'atlas@agents.test',
                to: ['b@example.test'],
                subject: 'Queued',
                preview: 'queued',
                at: '2026-12-02T09:00:00Z',
                injectionRisk: 'NONE',
                sendState: 'QUEUED',
                sendAt: '2026-12-02T11:00:00Z',
              },
            ],
            nextCursor: 'cursor-1',
          },
        },
      },
    },
    {
      user: {
        id: 'viewer',
        teamAgentMailbox: {
          id: 'agent',
          address: 'atlas@agents.test',
          notice: null,
          setup: {
            state: 'READY',
            reason: null,
            attempts: null,
            retryAt: null,
          },
          messages: {
            messages: [
              {
                id: 'agent:queued',
                direction: 'OUTBOUND',
                from: 'atlas@agents.test',
                to: ['b@example.test'],
                subject: 'Queued',
                preview: 'queued',
                at: '2026-12-02T09:00:00Z',
                injectionRisk: 'NONE',
                sendState: 'QUEUED',
                sendAt: '2026-12-02T11:00:00Z',
              },
              {
                id: 'agent:old',
                direction: 'INBOUND',
                from: 'c@example.test',
                to: ['atlas@agents.test'],
                subject: 'Old',
                preview: 'old',
                at: '2026-12-01T09:00:00Z',
                injectionRisk: 'HIGH',
                sendState: null,
                sendAt: null,
              },
            ],
            nextCursor: null,
          },
        },
      },
    },
  ]);

  expect(mailbox?.messages.map((message) => message.id)).toEqual([
    'agent:new',
    'agent:queued',
    'agent:old',
  ]);
});

it('reads no mailbox the server would not show the viewer', () => {
  expect(
    teamAgentMailbox([{ user: { id: 'viewer', teamAgentMailbox: null } }])
  ).toBeNull();
  expect(teamAgentMailbox([])).toBeNull();
});

it('reads a mailbox again only until it has an address, less often after a failed setup', () => {
  expect(
    mailboxSetupPollMs({
      address: null,
      setup: { state: 'PENDING', reason: null, retryAt: null },
    })
  ).toBe(5_000);
  expect(
    mailboxSetupPollMs({
      address: null,
      setup: {
        state: 'FAILED',
        reason: 'MAILBOX_LIMIT',
        retryAt: '2026-12-02T10:05:00Z',
      },
    })
  ).toBe(30_000);
  expect(
    mailboxSetupPollMs({
      address: 'atlas@agents.test',
      setup: { state: 'READY', reason: null, retryAt: null },
    })
  ).toBeUndefined();
  expect(mailboxSetupPollMs(null)).toBeUndefined();
});
