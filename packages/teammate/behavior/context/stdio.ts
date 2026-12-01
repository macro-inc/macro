/**
 * Starts one of the image's local stdio MCP servers for the agent's own
 * process (`capabilities/mcp/stdio.ts` decides when): an MCP client over
 * the server's stdin and stdout, under the sandbox every child runs under,
 * from a cleared environment plus what the catalog gives it.
 */
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js';
import type { StdioSession } from '../capabilities/mcp/stdio.ts';
import { childEnvironment } from './children.ts';
import type { StdioEntry } from './startup.ts';

const clientInfo = { name: 'macro-teammate', version: '1' };

/** How long one request may take here; the script gives up at its own deadline first. */
const requestTimeoutMs = 60_000;

/**
 * The argv that starts `entry` under `sandbox` (the argv prefix, or none).
 * Under bubblewrap the server dies with its bwrap (`--die-with-parent`), so
 * closing the client never leaves it running; what the server itself starts
 * shares the agent's pid namespace, and is the server's to stop.
 */
export const stdioArgv = (
  sandbox: readonly string[],
  entry: StdioEntry
): readonly [string, ...string[]] => {
  const [program, ...prefix] = sandbox;
  const argv = [entry.command, ...(entry.args ?? [])];
  if (program === undefined) return [entry.command, ...argv.slice(1)];
  const bwrap = /(^|\/)bwrap$/.test(program);
  return [program, ...(bwrap ? ['--die-with-parent'] : []), ...prefix, ...argv];
};

/** Starts `entry` under `sandbox` (the argv prefix, or none) and connects to it. */
export const startStdio =
  (sandbox: readonly string[]) =>
  async (_name: string, entry: StdioEntry): Promise<StdioSession> => {
    const [command, ...args] = stdioArgv(sandbox, entry);
    const transport = new StdioClientTransport({
      command,
      args,
      env: childEnvironment(process.env, entry.env ?? {}),
      // What a server prints there may hold anything it read; it is not kept.
      stderr: 'ignore',
    });
    let alive = true;
    const client = new Client(clientInfo);
    client.onclose = () => {
      alive = false;
    };
    await client.connect(transport);
    return {
      alive: () => alive,
      listTools: async (signal) => {
        const tools: unknown[] = [];
        let cursor: string | undefined;
        do {
          const page = await client.listTools(
            cursor === undefined ? undefined : { cursor },
            { signal, timeout: requestTimeoutMs }
          );
          tools.push(...page.tools);
          cursor = page.nextCursor;
        } while (cursor !== undefined);
        return tools;
      },
      callTool: (tool, input, signal) =>
        client.callTool({ name: tool, arguments: { ...input } }, undefined, {
          signal,
          timeout: requestTimeoutMs,
        }),
      close: async () => {
        alive = false;
        await client.close();
      },
    };
  };
