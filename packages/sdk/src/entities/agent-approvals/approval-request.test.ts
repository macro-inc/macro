import { describe, expect, test } from 'bun:test';
import { MacroClient } from '../../utils/client';
import {
  ApprovalNotFoundError,
  ApprovalUnusableError,
} from './approval-request';
import { AgentApprovalNamespace } from './namespace';

const state = {
  requestId: 'r1',
  status: 'approved',
  danger: 'payment',
  expiresAt: '2026-12-04T13:00:00Z',
  answeredAt: '2026-12-04T12:03:00Z',
  usedAt: '2026-12-04T12:04:00Z',
};

/** Document storage's approval routes: r1 can be spent once, for a payment. */
const storage = () => {
  let used = false;
  const server = Bun.serve({
    port: 0,
    hostname: '127.0.0.1',
    fetch: async (request) => {
      const { pathname } = new URL(request.url);
      if (pathname === '/agent-approvals/agent/requests/r1/use') {
        const { danger } = await request.json();
        if (danger !== 'payment')
          return Response.json({ code: 'danger_mismatch' }, { status: 409 });
        if (used)
          return Response.json({ code: 'already_used' }, { status: 409 });
        used = true;
        return Response.json(state);
      }
      if (pathname === '/agent-approvals/agent/requests/r1')
        return Response.json(state);
      return Response.json({ code: 'not_found' }, { status: 404 });
    },
  });
  const approvals = new AgentApprovalNamespace(
    new MacroClient({
      auth: { type: 'user', apiKey: 'mak_test' },
      hosts: { storage: `http://127.0.0.1:${server.port}` },
    }),
  );
  return { server, approvals };
};

describe('ApprovalRequest.use', () => {
  test('spends an approval once for its danger; another danger, a second use or an unknown request throw typed errors the agent can tell apart', async () => {
    const { server, approvals } = storage();
    try {
      const refusal = async (run: Promise<unknown>) => {
        try {
          await run;
          return undefined;
        } catch (error) {
          return error;
        }
      };
      const mismatch = await refusal(approvals.byId('r1').use('delete_data'));
      expect(mismatch).toBeInstanceOf(ApprovalUnusableError);
      expect(mismatch).toMatchObject({ reason: 'danger_mismatch' });

      const spent = await approvals.byId('r1').use('payment');
      expect(spent.usedAt).toBe('2026-12-04T12:04:00Z');

      expect(await refusal(approvals.byId('r1').use('payment'))).toMatchObject({
        reason: 'already_used',
      });
      expect(await refusal(approvals.byId('r9').get())).toBeInstanceOf(
        ApprovalNotFoundError,
      );
      expect((await approvals.byId('r1').get()).status).toBe('approved');
    } finally {
      server.stop(true);
    }
  });
});
