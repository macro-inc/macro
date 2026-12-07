/**
 * How a Pi tool call looks to the guards: by the name the model called it,
 * with a file path made absolute against where the wake works, so a guard
 * never resolves a path itself.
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

/** Pi's own tools a wake has: they run in the tool host. */
export const hostTools = ['bash', 'read', 'write', 'edit'] as const;

/** The host tools whose output isn't masked: a file's content. */
export const unmaskedHostTools: readonly (typeof hostTools)[number][] = [
  'read',
  'write',
  'edit',
];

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

/** A Pi tool call as the guards see it. */
export const guardCall = (
  tool: string,
  input: Readonly<Record<string, unknown>>,
  cwd: string
): { readonly tool: string; readonly input: unknown } => {
  if (!isHostTool(tool)) return { tool, input };
  const { path } = input;
  return {
    tool,
    input:
      typeof path === 'string'
        ? { ...input, path: isAbsolute(path) ? path : resolve(cwd, path) }
        : input,
  };
};
