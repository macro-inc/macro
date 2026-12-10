import type { MessagePart } from '@service-agent-fold/generated/types';
import { describe, expect, it } from 'vitest';
import { codeExecutionInput, isCallRecord } from './code-execution';

const execute = (input: unknown): MessagePart => ({
  kind: 'tool_use',
  id: 'call-1',
  name: { kind: 'mcp', server: 'macro_internal', tool: 'ExecuteCode' },
  status: 'completed',
  detail: {
    kind: 'other',
    acpKind: 'other',
    input,
    output: null,
    result: null,
    error: null,
  },
});

describe('codeExecutionInput', () => {
  it('reads a permissions program: its sdk is the saved source', () => {
    const part = execute({
      acting_as: 'user',
      turn_id: 't',
      sdk: 'await macro.tasks.list({})',
      module: 'export const f = () => 1;',
    });
    expect(codeExecutionInput(part)).toEqual({
      executionId: undefined,
      source: 'await macro.tasks.list({})',
      program: {
        sdk: 'await macro.tasks.list({})',
        module: 'export const f = () => 1;',
      },
    });
    expect(isCallRecord(part, 'await macro.tasks.list({})')).toBe(true);
    expect(isCallRecord(part, 'another program')).toBe(false);
  });

  it('reads a TypeScript program without a program row', () => {
    expect(codeExecutionInput(execute({ source: 'return 1;' }))).toEqual({
      executionId: undefined,
      source: 'return 1;',
      program: undefined,
    });
  });
});
