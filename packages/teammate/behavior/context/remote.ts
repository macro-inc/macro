/**
 * Connects to one of the agent's own remote MCP servers for its own
 * process (`capabilities/mcp/host.ts` decides when): an MCP client over
 * streamable HTTP, with the auth header made from the vault value the
 * agent's process reads at connect time, for the wake that asked. The value
 * lives only in this connection's headers: never a file, a log, a span or a
 * script.
 */
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import type { Session } from '../capabilities/mcp/host.ts';
import {
  authHeader,
  type OwnAuth,
  type OwnServer,
} from '../capabilities/mcp/own.ts';

const clientInfo = { name: 'macro-teammate', version: '1' };

/** How long one request may take here; the script gives up at its own deadline first. */
const requestTimeoutMs = 60_000;

/** Connects to `server`, reading its auth value from the vault (`secret`) for `wake` when it has auth. */
export const startRemote =
  (
    secret: (
      auth: OwnAuth,
      serverUrl: string,
      wake: string | undefined
    ) => Promise<string>
  ) =>
  async (
    _name: string,
    server: OwnServer,
    wake: string | undefined
  ): Promise<Session> => {
    const headers =
      server.auth === undefined
        ? {}
        : authHeader(server.auth, await secret(server.auth, server.url, wake));
    const transport = new StreamableHTTPClientTransport(new URL(server.url), {
      requestInit: { headers: { ...headers } },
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
