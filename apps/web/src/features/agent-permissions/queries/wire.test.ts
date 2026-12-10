import type { MessagePart } from '@service-agent-fold/generated/types';
import { describe, expect, it } from 'vitest';
import {
  holdApprover,
  isChangePermissions,
  isShowPermissions,
  parseChangePermissions,
  parseExecutionPermission,
  parsePermissionHold,
  parseShowPermissions,
  receiptPermission,
} from './wire';

const SEND = {
  method: 'emails.send',
  entity: 'email',
  entityLabel: 'Email',
  kind: 'send',
  summary: 'Sends an email.',
} as const;

type ToolUsePart = Extract<MessagePart, { kind: 'tool_use' }>;

/** A call whose structured result arrived; a string result is JSON text. */
function call(tool: string, result: unknown, server = 'macro_internal') {
  return {
    kind: 'tool_use',
    id: 'call-1',
    name: { kind: 'mcp', server, tool },
    status: 'completed',
    detail: {
      kind: 'other',
      acpKind: 'other',
      input: null,
      output: typeof result === 'string' ? result : null,
      result: typeof result === 'string' ? null : result,
      error: null,
    },
  } satisfies ToolUsePart;
}

describe('parsePermissionHold', () => {
  it('reads the program, module and asked methods', () => {
    expect(
      parsePermissionHold({
        executionId: 'e1',
        sdk: 'await macro.emails.send({})',
        module: null,
        methods: [SEND],
      })
    ).toEqual({
      executionId: 'e1',
      sdk: 'await macro.emails.send({})',
      module: undefined,
      methods: [SEND],
    });
  });

  it('refuses arguments of another shape, such as an MCP tool call', () => {
    expect(parsePermissionHold({ query: 'x' })).toBeUndefined();
    expect(
      parsePermissionHold({ sdk: 'x', methods: [{ ...SEND, kind: 'create' }] })
    ).toBeUndefined();
  });
});

describe('holdApprover', () => {
  it('reads an approver the generated type does not declare yet', () => {
    expect(holdApprover({ approver: 'wolf@example.com' })).toBe(
      'wolf@example.com'
    );
    expect(holdApprover({ approver: '' })).toBeUndefined();
    expect(holdApprover({})).toBeUndefined();
  });
});

describe('parseExecutionPermission', () => {
  it('reads blocked, declined and allowed records', () => {
    expect(
      parseExecutionPermission({
        status: 'blocked',
        methods: [{ ...SEND, state: 'deny', level: 'kind' }],
      })?.status
    ).toBe('blocked');
    expect(
      parseExecutionPermission({
        status: 'declined',
        reason: 'expired',
        methods: [SEND],
      })
    ).toEqual({ status: 'declined', reason: 'expired', methods: [SEND] });
    expect(
      parseExecutionPermission({
        status: 'allowed',
        asked: [SEND],
        scope: 'session',
        answeredBy: null,
      })
    ).toEqual({ status: 'allowed', asked: [SEND], scope: 'session' });
  });

  it('leaves out denied methods the SDK does not know, as the gate sends them', () => {
    const unknown = { method: 'Ghost.haunt', state: 'deny', level: 'unknown' };
    const denied = { ...SEND, state: 'deny', level: 'kind' };
    expect(
      parseExecutionPermission({
        status: 'blocked',
        methods: [unknown, denied],
      })
    ).toEqual({ status: 'blocked', methods: [denied] });
    expect(
      parseExecutionPermission({ status: 'blocked', methods: [unknown] })
    ).toBeUndefined();
  });

  it('is undefined when absent or unknown', () => {
    expect(parseExecutionPermission(undefined)).toBeUndefined();
    expect(parseExecutionPermission({ status: 'later' })).toBeUndefined();
  });
});

describe('receiptPermission', () => {
  it('reads the permission off an ExecuteCode receipt', () => {
    const part = call('ExecuteCode', {
      executionId: '0b8f3c0e-8a0b-4c6e-9d2f-1a2b3c4d5e6f',
      status: 'failed',
      error: 'blocked',
      permission: { status: 'declined', reason: 'denied', methods: [SEND] },
    });
    expect(receiptPermission(part)).toEqual({
      status: 'declined',
      reason: 'denied',
      methods: [SEND],
    });
  });

  it('is undefined for a receipt without one (flag off)', () => {
    expect(
      receiptPermission(
        call('ExecuteCode', { executionId: 'x', status: 'succeeded' })
      )
    ).toBeUndefined();
  });
});

describe('permission tool results', () => {
  const show = {
    agentId: 'bot-1',
    policyId: 'policy-1',
    sessionId: 'session-1',
    rows: [
      {
        target: { entity: 'tasks', kind: 'write' },
        state: 'ask',
        level: 'entity_kind',
      },
      {
        target: { kind: 'send' },
        state: 'deny',
        level: 'kind',
        methods: [SEND],
      },
    ],
    message: 'Shown.',
  };
  const change = {
    agentId: 'bot-1',
    policyId: 'policy-1',
    sessionId: 'session-1',
    reason: 'You asked',
    applied: [{ target: { kind: 'delete' }, from: 'allow', to: 'ask' }],
    proposed: [
      {
        target: { entity: 'tasks', kind: 'write' },
        current: 'ask',
        proposed: 'allow',
        methodCount: 3,
      },
    ],
    message: 'Proposed.',
  };

  it('reads ShowPermissions, keeping entity × kind targets apart from kinds', () => {
    const result = parseShowPermissions(call('ShowPermissions', show));
    expect(result?.rows.map((row) => row.target)).toEqual([
      { entity: 'tasks', kind: 'write' },
      { kind: 'send' },
    ]);
    expect(result?.rows[1]?.methods).toEqual([SEND]);
  });

  it('reads ChangePermissions, also from a JSON string', () => {
    expect(
      parseChangePermissions(call('ChangePermissions', JSON.stringify(change)))
        ?.proposed[0]?.methodCount
    ).toBe(3);
  });

  it('selects the cards only for Macro’s internal server', () => {
    expect(isShowPermissions(call('ShowPermissions', show))).toBe(true);
    expect(isChangePermissions(call('ChangePermissions', change))).toBe(true);
    expect(
      isShowPermissions(call('ShowPermissions', show, 'someone-else'))
    ).toBe(false);
  });
});
