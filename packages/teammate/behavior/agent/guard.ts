/**
 * A guardrail on what a run of the agent may do with a tool. Guards are pure:
 * given the call, each returns why it is refused, or undefined to let it by.
 * Every tool call of a wake is held to them before it runs (Pi's `tool_call`
 * hook), by the names and inputs the model sees.
 */
import type { Origin } from './origin.ts';
export type ToolCall = {
  /** The tool's name as the model sees it: `bash`, `write`, `RunCapabilityScript`, or a desktop tool's `mcp__<server>__<tool>`. */
  readonly tool: string;
  readonly input: unknown;
  /** Where the session is working. */
  readonly cwd: string;
  /** The session's environment, for guards that depend on who it runs as. */
  readonly environment: Readonly<Record<string, string | undefined>>;
  /** The event that woke the run, for guards that depend on why it runs. Absent for a session outside the agent's process. */
  readonly event?: {
    readonly name: string;
    readonly payload: unknown;
  };
  /** Who and what woke the run, as the runtime recorded it. Absent for a session outside the agent's process. */
  readonly origin?: Origin;
};

export type Guard = {
  readonly name: string;
  readonly check: (call: ToolCall) => string | undefined;
};

/** The first refusal among the guards, with the guard's name, or undefined if every one lets the call by. */
export const refusal = (
  guards: readonly Guard[],
  call: ToolCall
): string | undefined =>
  guards
    .map(({ name, check }) => {
      const reason = check(call);
      return reason === undefined ? undefined : `${name}: ${reason}`;
    })
    .find((reason) => reason !== undefined);

/** The wake's own tools, by the names the model calls them. */
export const scriptTool = 'RunCapabilityScript';
export const describeTool = 'DescribeCapabilities';

/** The command of a bash call, or undefined for any other tool. */
export const bashCommand = ({ tool, input }: ToolCall): string | undefined =>
  tool === 'bash' &&
  typeof input === 'object' &&
  input !== null &&
  'command' in input &&
  typeof input.command === 'string'
    ? input.command
    : undefined;

/** The file a write or edit call changes (absolute: the wake resolves it), or undefined for any other tool. */
export const editedFile = ({ tool, input }: ToolCall): string | undefined =>
  (tool === 'write' || tool === 'edit') &&
  typeof input === 'object' &&
  input !== null &&
  'path' in input &&
  typeof input.path === 'string'
    ? input.path
    : undefined;
