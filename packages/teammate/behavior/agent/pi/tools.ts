/**
 * How a Pi tool call looks to the guards. The guards were written against
 * Claude Code's names (`Bash`, `Write`, `Edit`, `mcp__<server>__<tool>`) and
 * inputs (`file_path`), so each Pi call is shown to them in that shape: one
 * set of guards for both brains, unchanged.
 */
import { isAbsolute, resolve } from 'node:path';
import {
  createBashToolDefinition,
  createEditToolDefinition,
  createReadToolDefinition,
  createWriteToolDefinition,
  defineTool,
  type ToolDefinition,
} from '@earendil-works/pi-coding-agent';
import type { ToolHost } from '../../context/tool-host/index.ts';
import { capabilityServer } from '../wake.ts';

/** Pi's own tools a wake has: they run in the tool host. */
export const hostTools = ['bash', 'read', 'write', 'edit'] as const;

/** Claude Code's name of each of Pi's tools, which the guards match on. */
const guardNames: Readonly<Record<(typeof hostTools)[number], string>> = {
  bash: 'Bash',
  read: 'Read',
  write: 'Write',
  edit: 'Edit',
};

/** Pi's own tools (`hostTools`), each run in `host`. */
export const hostToolDefinitions = (
  cwd: string,
  host: ToolHost
): readonly ToolDefinition[] => [
  defineTool(
    createBashToolDefinition(cwd, {
      operations: host.bash,
      exposeSessionEnvironment: false,
    })
  ),
  defineTool(createReadToolDefinition(cwd, { operations: host.read })),
  defineTool(createWriteToolDefinition(cwd, { operations: host.write })),
  defineTool(createEditToolDefinition(cwd, { operations: host.edit })),
];

const isHostTool = (name: string): name is (typeof hostTools)[number] =>
  hostTools.some((tool) => tool === name);

/** The wake's own tools, which Claude Code saw on the `agent` MCP server. */
const ownTools: readonly string[] = [
  'RunCapabilityScript',
  'DescribeCapabilities',
];

/** A Pi tool call as the guards see it. */
export const guardCall = (
  tool: string,
  input: Readonly<Record<string, unknown>>,
  cwd: string
): { readonly tool: string; readonly input: unknown } => {
  if (isHostTool(tool)) {
    const { path, timeout, ...rest } = input;
    return {
      tool: guardNames[tool],
      input: {
        ...rest,
        ...(typeof path === 'string'
          ? { file_path: isAbsolute(path) ? path : resolve(cwd, path) }
          : {}),
        // Pi's bash takes seconds, Claude Code's milliseconds, which the guards compare against.
        ...(typeof timeout === 'number' ? { timeout: timeout * 1000 } : {}),
      },
    };
  }
  if (ownTools.includes(tool))
    return { tool: `mcp__${capabilityServer}__${tool}`, input };
  return { tool, input };
};
