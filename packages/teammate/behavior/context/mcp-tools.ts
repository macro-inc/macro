/**
 * The computer's stdio MCP servers (the desktop's computer use) as Pi tools,
 * for one wake: each server is started under the sandbox, as Claude Code
 * started it, and each of its tools is `mcp__<server>__<tool>`, the name the
 * prompts and guards already use.
 */
import type { ToolDefinition } from '@earendil-works/pi-coding-agent';
import { defineTool } from '@earendil-works/pi-coding-agent';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js';
import { Type } from 'typebox';
import { z } from 'zod';
import type { ExtraTools } from '../agent/pi/index.ts';
import type { McpServer } from './startup.ts';

const clientInfo = { name: 'teammate', version: '1' };

/** What an MCP tool answers, as far as a model can use it: text and images. */
const Content = z.array(
  z.union([
    z.object({ type: z.literal('text'), text: z.string() }),
    z.object({
      type: z.literal('image'),
      data: z.string(),
      mimeType: z.string(),
    }),
    z.object({ type: z.string() }).loose(),
  ])
);

const answer = (content: unknown) =>
  Content.parse(content).map((block) =>
    block.type === 'text' && 'text' in block && typeof block.text === 'string'
      ? { type: 'text' as const, text: block.text }
      : block.type === 'image' &&
          'data' in block &&
          typeof block.data === 'string' &&
          'mimeType' in block &&
          typeof block.mimeType === 'string'
        ? { type: 'image' as const, data: block.data, mimeType: block.mimeType }
        : { type: 'text' as const, text: `[${block.type} content]` }
  );

export const mcpTools =
  ({
    servers,
    sandbox,
    environment,
  }: {
    readonly servers: Readonly<Record<string, McpServer>>;
    readonly sandbox: readonly string[];
    /** The environment every server starts from; a server's own `env` is added. */
    readonly environment: () => Promise<Readonly<Record<string, string>>>;
  }) =>
  async (): Promise<ExtraTools> => {
    const base = await environment();
    const connected = await Promise.all(
      Object.entries(servers).map(async ([name, server]) => {
        try {
          return await connect(name, server);
        } catch {
          // The wake goes on without this server's tools; its status says so.
          return {
            name,
            status: 'failed',
            close: async () => undefined,
            tools: [],
          };
        }
      })
    );
    return {
      tools: connected.flatMap(({ tools }) => tools),
      servers: connected.map(({ name, status }) => ({ name, status })),
      close: async () => {
        await Promise.all(connected.map(({ close }) => close()));
      },
    };

    async function connect(name: string, server: McpServer) {
      const [command = server.command, ...args] = [
        ...sandbox,
        server.command,
        ...(server.args ?? []),
      ];
      const client = new Client(clientInfo);
      await client.connect(
        new StdioClientTransport({
          command,
          args,
          env: { ...base, ...server.env },
          stderr: 'inherit',
        })
      );
      const { tools } = await client.listTools();
      return {
        name,
        status: 'connected',
        close: () => client.close(),
        tools: tools.map(
          (tool): ToolDefinition =>
            defineTool({
              name: `mcp__${name}__${tool.name}`,
              label: tool.title ?? tool.name,
              description: tool.description ?? tool.name,
              parameters: Type.Unsafe<Record<string, unknown>>(
                tool.inputSchema
              ),
              execute: async (_id, input, signal) => {
                const result = await client.callTool(
                  { name: tool.name, arguments: input },
                  undefined,
                  signal === undefined ? {} : { signal }
                );
                const content = answer(result.content);
                if (result.isError === true)
                  throw new Error(
                    content
                      .map((block) => (block.type === 'text' ? block.text : ''))
                      .join('\n')
                  );
                return { content, details: {} };
              },
            })
        ),
      };
    }
  };
