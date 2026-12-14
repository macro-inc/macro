import { Telemetry } from '@macro-inc/observability';
import {
  buildTools,
  catalog,
  errorResult,
  handleClasses,
  InputValidators,
  OPERATION_INPUT,
  type Operation,
  OperationError,
  type OperationResult,
  runOperation,
  type Tool,
  type ToolGrouping,
} from '@macro-inc/sdk-mcp';
import { Server } from '@modelcontextprotocol/sdk/server/index.js';
import { WebStandardStreamableHTTPServerTransport } from '@modelcontextprotocol/sdk/server/webStandardStreamableHttp.js';
import {
  CallToolRequestSchema,
  ErrorCode,
  ListToolsRequestSchema,
  McpError,
} from '@modelcontextprotocol/sdk/types.js';
import { match } from 'ts-pattern';
import { z } from 'zod';
import { HOSTS, type ServiceName } from '../../../packages/sdk/src/config';
import { Macro } from '../../../packages/sdk/src/macro';
import { MacroApiError } from '../../../packages/sdk/src/utils/unwrap';
import type { Config } from './config';
import {
  keyBytes,
  PersonTokenError,
  type PersonTokens,
  personTokenKey,
} from './person-tokens';

/** Where MCP clients discover this resource server's authorization server. */
export const PROTECTED_RESOURCE_PATH = '/.well-known/oauth-protected-resource';

/** Where OpenAI checks that the app's MCP server is on a domain it owns. */
export const OPENAI_APPS_CHALLENGE_PATH = '/.well-known/openai-apps-challenge';

const SERVER_INFO = { name: 'macro', title: 'Macro', version: '1.0.0' };

/**
 * Tools, and MCP Events as ChatGPT looks for it: a top-level `events`
 * capability, which the SDK's capability type doesn't name yet (a variable,
 * so the extra key is allowed). Offered only where the public MCP server
 * answers `events/list` for the user (its rollout flags).
 */
const CAPABILITIES = { tools: {} };
const CAPABILITIES_WITH_EVENTS = { ...CAPABILITIES, events: {} };
/** Most of a request body read to see whether it is an `initialize`. */
const INITIALIZE_PEEK_BYTES = 64 * 1024;
/** How long `initialize` waits for the public MCP server's `events/list`. */
const EVENTS_PROBE_TIMEOUT_MS = 5_000;

/** The tool that turns person tokens back into names and emails. */
export const PEOPLE_TOOL = 'people_read';

const MAX_PEOPLE = 20;

/**
 * The MCP Events methods ChatGPT calls (developers.openai.com/plugins/build/mcp-events),
 * answered by the public MCP server, which keeps the subscriptions.
 */
export const EVENTS_METHODS = [
  'events/list',
  'events/subscribe',
  'events/unsubscribe',
] as const;

type EventsMethod = (typeof EVENTS_METHODS)[number];

/**
 * The events methods are forwarded under this prefix
 * (`com.macro/chatgpt/events/subscribe`), which tells the public MCP server
 * to answer in the draft ChatGPT follows and deliver to it as such. It grants
 * nothing. A server from before ChatGPT's profile has no such methods and
 * answers method-not-found, so it never stores a subscription that would
 * deliver unredacted.
 */
export const EVENTS_METHOD_PREFIX = 'com.macro/chatgpt/';

/** The MCP revision whose events methods the public MCP server serves. */
const EVENTS_PROTOCOL_VERSION = '2026-07-28';

/**
 * What a stateless 2026-07-28 request carries in `params._meta` in place of
 * an `initialize` handshake: its revision and that this client speaks the
 * events extension. The public MCP server refuses a request without them.
 */
const EVENTS_REQUEST_META = {
  'io.modelcontextprotocol/protocolVersion': EVENTS_PROTOCOL_VERSION,
  'io.modelcontextprotocol/clientCapabilities': {
    extensions: { 'io.modelcontextprotocol/events': {} },
  },
};

/**
 * Where the public MCP server names the profile it answered under. An answer
 * without it is refused, as a second guard behind the method prefix.
 */
const EVENTS_PROFILE_META = 'com.macro/eventsProfile';

/** A JSON-RPC error relayed with its code, message and data as the public MCP server sent them. */
class RelayedError extends Error {
  constructor(
    readonly code: number,
    message: string,
    readonly data: unknown
  ) {
    super(message);
    this.name = 'RelayedError';
  }
}

const RELAYED = z.union([
  z.object({ result: z.record(z.string(), z.unknown()) }),
  z.object({
    error: z.object({
      code: z.number().int(),
      message: z.string(),
      data: z.unknown().optional(),
    }),
  }),
]);

function eventsRequestSchema(method: EventsMethod) {
  return z.object({
    method: z.literal(method),
    params: z.record(z.string(), z.unknown()).optional(),
  });
}

const PEOPLE_LISTED = {
  name: PEOPLE_TOOL,
  title: 'Look up people',
  description:
    "Other tools return people as tokens (person_u_… for a Macro user, person_e_… for an email address) instead of their user ids and emails. Pass those tokens back as they are wherever a tool takes a user id or email (assigning, mentioning, sharing, filtering by person). Call this tool only when the user asks for someone's contact details or needs their email address: it returns each token's name and email.",
  inputSchema: {
    type: 'object' as const,
    properties: {
      tokens: {
        type: 'array',
        items: { type: 'string' },
        minItems: 1,
        maxItems: MAX_PEOPLE,
        description: 'Person tokens from earlier results.',
      },
    },
    required: ['tokens'],
    additionalProperties: false,
  },
  annotations: {
    title: 'Look up people',
    readOnlyHint: true,
    destructiveHint: false,
    idempotentHint: true,
    openWorldHint: false,
  },
};

/** Viewer ids by a hash of the bearer, so a person token costs one lookup per token, not per call. */
const VIEWERS = new Map<string, Promise<string>>();
const MAX_VIEWERS = 1000;

async function bearerKey(token: string) {
  const digest = await crypto.subtle.digest(
    'SHA-256',
    new TextEncoder().encode(token)
  );
  return btoa(String.fromCharCode(...new Uint8Array(digest)));
}

function isServiceName(name: string): name is ServiceName {
  return name in HOSTS.local;
}

function bearerToken(request: Request) {
  const header = request.headers.get('authorization') ?? '';
  const token = /^Bearer\s+(\S+)$/i.exec(header)?.[1];
  return token || undefined;
}

/**
 * The operation a tool call names, and the inputs left for it. A `method`
 * tool is its one operation; an `entity` tool names it in `op`, even when it
 * has only one.
 */
function selectOperation(
  grouping: ToolGrouping,
  tool: Tool,
  args: Readonly<Record<string, unknown>>
): { operation: Operation; input: Record<string, unknown> } | undefined {
  if (grouping === 'method') {
    const [only] = tool.operations.values();
    return only ? { operation: only, input: { ...args } } : undefined;
  }
  const { [OPERATION_INPUT]: name, ...input } = args;
  const operation =
    typeof name === 'string' ? tool.operations.get(name) : undefined;
  return operation ? { operation, input } : undefined;
}

function protectedResourceMetadata(config: Config) {
  return {
    resource: config.RESOURCE_URL,
    authorization_servers: [config.AUTHORIZATION_SERVER_URL],
    bearer_methods_supported: ['header'],
    resource_name: 'Macro',
  };
}

/** Whether the public MCP server refused this request's bearer. */
type Upstream = { unauthorized: boolean };

/**
 * Marks `upstream` for a bearer Macro refused, so the HTTP request is answered
 * with a 401: only that sends the client back to sign in, a JSON-RPC error
 * would not. Returns the error to throw.
 */
function signIn(
  span: { setAttr(key: string, value: string): void },
  upstream: Upstream
): RelayedError {
  upstream.unauthorized = true;
  span.setAttr('mcp.outcome', 'unauthorized');
  return new RelayedError(
    ErrorCode.InternalError,
    'Sign in to Macro.',
    undefined
  );
}

/** The 401 that sends an MCP client to the authorization server (RFC 9728). */
function unauthorized(config: Config) {
  const metadata = new URL(
    `${PROTECTED_RESOURCE_PATH}${new URL(config.RESOURCE_URL).pathname}`,
    config.RESOURCE_URL
  );
  return Response.json(
    { error: 'invalid_token', error_description: 'Sign in to Macro.' },
    {
      status: 401,
      headers: {
        'www-authenticate': `Bearer resource_metadata="${metadata.href}"`,
      },
    }
  );
}

/**
 * The Worker's request handler: protected-resource metadata, and the MCP
 * endpoint, a stateless Streamable HTTP server whose tools run the SDK as
 * the bearer token's user.
 */
export function createHandler(config: Config) {
  const tools = buildTools(catalog, config.TOOL_GROUPING);
  const toolsByName = new Map(tools.map((tool) => [tool.name, tool]));
  const listed = tools.map(
    ({ name, title, description, inputSchema, annotations }) => ({
      name,
      title,
      description,
      inputSchema: { ...inputSchema, type: 'object' as const },
      annotations,
    })
  );
  const validators = new InputValidators(catalog);
  const hosts = Object.fromEntries(
    Object.entries(config.MACRO_HOSTS ?? {}).filter(([name]) =>
      isServiceName(name)
    )
  );
  const mcpPath = new URL(config.RESOURCE_URL).pathname;
  const personKey = personTokenKey(
    (config.PERSON_TOKEN_KEY && keyBytes(config.PERSON_TOKEN_KEY)) ||
      crypto.getRandomValues(new Uint8Array(32))
  );

  function macroFor(token: string) {
    return new Macro({
      token,
      env: config.MACRO_ENV,
      ...(Object.keys(hosts).length ? { hosts } : {}),
    });
  }

  /** Person tokens for the bearer's user, who is looked up only when needed. */
  function personTokens(token: string): PersonTokens {
    return personKey(async () => {
      const key = await bearerKey(token);
      let viewer = VIEWERS.get(key);
      if (!viewer) {
        if (VIEWERS.size >= MAX_VIEWERS) VIEWERS.clear();
        viewer = macroFor(token).myPrincipalId();
        viewer.catch(() => VIEWERS.delete(key));
        VIEWERS.set(key, viewer);
      }
      return viewer;
    });
  }

  /** `people_read`: each token's name and email, the only output that carries them. */
  async function lookUpPeople(
    args: Readonly<Record<string, unknown>>,
    token: string
  ): Promise<OperationResult> {
    const tokens = args.tokens;
    if (
      !Array.isArray(tokens) ||
      !tokens.length ||
      tokens.length > MAX_PEOPLE ||
      !tokens.every((item) => typeof item === 'string')
    )
      return errorResult(
        new OperationError(
          'invalid',
          `tokens: pass 1 to ${MAX_PEOPLE} person tokens`
        )
      );
    const people = personTokens(token);
    const macro = macroFor(token);
    const found = await Promise.all(
      tokens.map(async (personToken: string) => {
        try {
          const identifier = await people.open(personToken);
          const email = identifier.replace(/^macro\|/, '');
          if (identifier === email) return { token: personToken, email };
          const name = await macro.users
            .byId(identifier)
            .name()
            .catch(() => undefined);
          return { token: personToken, ...(name ? { name } : {}), email };
        } catch (error) {
          if (error instanceof PersonTokenError)
            return { token: personToken, error: error.message };
          throw error;
        }
      })
    );
    return {
      content: [
        {
          type: 'text',
          text: found
            .map((person) =>
              'email' in person
                ? `${person.token}: ${'name' in person ? `${person.name} <${person.email}>` : person.email}`
                : `${person.token}: ${person.error}`
            )
            .join('\n'),
        },
      ],
      structuredContent: { people: found },
    };
  }

  async function callTool(
    tool: Tool,
    args: Readonly<Record<string, unknown>>,
    token: string
  ): Promise<OperationResult> {
    return Telemetry.span('mcp_chatgpt.tool_call', async (span) => {
      span.setAttr('mcp.tool', tool.name);
      const selected = selectOperation(config.TOOL_GROUPING, tool, args);
      if (!selected) {
        span.setAttr('mcp.outcome', 'invalid');
        return errorResult(
          new OperationError(
            'invalid',
            `Pass ${OPERATION_INPUT} as one of: ${[...tool.operations.keys()].join(', ')}`
          )
        );
      }
      span.setAttr('mcp.operation', selected.operation.name);
      span.setAttr('mcp.hint', selected.operation.hint);
      const people = personTokens(token);
      let input: Record<string, unknown>;
      try {
        const revealed = await people.reveal(selected.input);
        input =
          typeof revealed === 'object' && revealed !== null
            ? { ...revealed }
            : {};
      } catch (error) {
        span.setAttr('mcp.outcome', 'invalid');
        if (error instanceof PersonTokenError)
          return errorResult(new OperationError('invalid', error.message));
        throw error;
      }
      const raw = await runOperation({
        operation: selected.operation,
        input,
        macro: macroFor(token),
        catalog,
        classes: handleClasses,
        validators,
      });
      // ChatGPT sees people as tokens, never their user ids or emails.
      let result: OperationResult;
      try {
        result = (await people.conceal(raw)) as OperationResult;
      } catch {
        span.setAttr('mcp.outcome', 'internal');
        return errorResult(
          new OperationError(
            'internal',
            "Couldn't protect people in the result."
          )
        );
      }
      const error = result.structuredContent.error;
      const code =
        typeof error === 'object' && error !== null && 'code' in error
          ? String(error.code)
          : 'ok';
      span.setAttr('mcp.outcome', code);
      return result;
    });
  }

  const eventsUrl = new URL('/mcp', config.AUTHORIZATION_SERVER_URL).href;

  /**
   * An MCP Events request, answered by the public MCP server as the bearer's
   * user. Person tokens in its arguments go back to the ids they replaced
   * (only there: the callback URL and secret are forwarded as sent), and any
   * that come back are sealed again. A bearer the public MCP server refuses
   * marks `upstream`, so the HTTP request is answered with a 401.
   */
  async function forwardEvents(
    method: EventsMethod,
    params: Record<string, unknown> | undefined,
    token: string,
    upstream: Upstream,
    signal?: AbortSignal
  ): Promise<Record<string, unknown>> {
    return Telemetry.span('mcp_chatgpt.events', async (span) => {
      span.setAttr('mcp.method', method);
      // No event name here: the name is the caller's text until the MCP
      // server checks it, and its span records it only then.
      const people = personTokens(token);
      // ChatGPT's own `_meta` is for this server; the public MCP server gets
      // the 2026-07-28 request metadata in its place.
      const { _meta: _chatgptMeta, ...ownParams } = params ?? {};
      let revealed: Record<string, unknown>;
      try {
        revealed = {
          ...ownParams,
          ...('arguments' in ownParams
            ? { arguments: await people.reveal(ownParams.arguments) }
            : {}),
          _meta: EVENTS_REQUEST_META,
        };
      } catch (error) {
        // Opening a person token asks Macro who the viewer is, and a refused
        // bearer is refused there first.
        if (error instanceof MacroApiError && error.status === 401)
          throw signIn(span, upstream);
        span.setAttr('mcp.outcome', 'invalid');
        if (error instanceof PersonTokenError)
          throw new RelayedError(
            ErrorCode.InvalidParams,
            error.message,
            undefined
          );
        throw error;
      }
      const forwardedMethod = `${EVENTS_METHOD_PREFIX}${method}`;
      const headers: Record<string, string> = {
        authorization: `Bearer ${token}`,
        'content-type': 'application/json',
        accept: 'application/json, text/event-stream',
        'mcp-protocol-version': EVENTS_PROTOCOL_VERSION,
        // The 2026-07-28 HTTP transport routes by these, and refuses a
        // request without Mcp-Method or with an Mcp-Name that isn't the
        // body's name.
        'mcp-method': forwardedMethod,
        ...(typeof params?.name === 'string'
          ? { 'mcp-name': params.name }
          : {}),
      };
      span.injectTraceHeaders(headers);
      const response = await fetch(eventsUrl, {
        method: 'POST',
        signal,
        headers,
        body: JSON.stringify({
          jsonrpc: '2.0',
          id: 1,
          method: forwardedMethod,
          params: revealed,
        }),
      });
      span.setAttr('http.response.status_code', response.status);
      if (response.status === 401) {
        // The bearer expired or was revoked.
        const refused = signIn(span, upstream);
        await response.body?.cancel().catch(() => undefined);
        throw refused;
      }
      const relayed = RELAYED.safeParse(
        await response.json().catch(() => undefined)
      );
      if (!relayed.success) {
        span.setAttr('mcp.outcome', 'upstream');
        throw new RelayedError(
          ErrorCode.InternalError,
          "Macro couldn't answer the events request.",
          undefined
        );
      }
      if ('error' in relayed.data) {
        const { code, message, data } = relayed.data.error;
        const concealed = await concealAnswer(span, upstream, people, {
          message,
          data,
        });
        span.setAttr('mcp.outcome', String(code));
        throw new RelayedError(code, String(concealed.message), concealed.data);
      }
      const { _meta: meta, ...result } = relayed.data.result;
      if (
        typeof meta !== 'object' ||
        meta === null ||
        (meta as Record<string, unknown>)[EVENTS_PROFILE_META] !== 'chatgpt'
      ) {
        span.setAttr('mcp.outcome', 'profile_ignored');
        throw new RelayedError(
          ErrorCode.InternalError,
          "Macro's events service isn't ready for ChatGPT yet.",
          undefined
        );
      }
      const concealed = await concealAnswer(span, upstream, people, result);
      span.setAttr('mcp.outcome', 'ok');
      return concealed as Record<string, unknown>;
    });
  }

  /** `answer` with its people sealed, or an internal error if they can't be. */
  async function concealAnswer<T>(
    span: { setAttr(key: string, value: string): void },
    upstream: Upstream,
    people: ReturnType<typeof personTokens>,
    answer: T
  ): Promise<T> {
    try {
      return (await people.conceal(answer)) as T;
    } catch (error) {
      if (error instanceof MacroApiError && error.status === 401)
        throw signIn(span, upstream);
      span.setAttr('mcp.outcome', 'internal');
      throw new RelayedError(
        ErrorCode.InternalError,
        "Couldn't protect people in the answer.",
        undefined
      );
    }
  }

  /**
   * Whether `request` is an `initialize`, the one answer that carries the
   * capabilities. Reads at most `INITIALIZE_PEEK_BYTES` of a copy; a body
   * that is larger or isn't one JSON-RPC request is left to the transport,
   * which bounds and checks it.
   */
  async function isInitialize(request: Request): Promise<boolean> {
    if (request.method !== 'POST') return false;
    const reader = request.clone().body?.getReader();
    if (!reader) return false;
    const decoder = new TextDecoder();
    let text = '';
    let size = 0;
    let body: unknown;
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        size += value.byteLength;
        if (size > INITIALIZE_PEEK_BYTES) {
          // Not awaited: a tee branch's cancel settles only once the
          // transport is done with the other branch too.
          reader.cancel().catch(() => undefined);
          return false;
        }
        text += decoder.decode(value, { stream: true });
      }
      body = JSON.parse(text + decoder.decode());
    } catch {
      return false;
    }
    return (
      typeof body === 'object' &&
      body !== null &&
      (body as Record<string, unknown>).method === 'initialize'
    );
  }

  /**
   * Whether MCP Events is on for the bearer's user: the public MCP server
   * answers ChatGPT's `events/list` only then, so anything else (a refusal,
   * an outage, no answer within `EVENTS_PROBE_TIMEOUT_MS`) leaves the
   * capability out. A refused bearer still marks `upstream`.
   */
  async function eventsOffered(
    token: string,
    upstream: Upstream
  ): Promise<boolean> {
    try {
      await forwardEvents(
        'events/list',
        undefined,
        token,
        upstream,
        AbortSignal.timeout(EVENTS_PROBE_TIMEOUT_MS)
      );
      return true;
    } catch {
      return false;
    }
  }

  function mcpServer(token: string, upstream: Upstream, events: boolean) {
    const server = new Server(SERVER_INFO, {
      capabilities: events ? CAPABILITIES_WITH_EVENTS : CAPABILITIES,
    });
    for (const method of EVENTS_METHODS)
      server.setRequestHandler(eventsRequestSchema(method), (request) =>
        forwardEvents(method, request.params, token, upstream)
      );
    server.setRequestHandler(ListToolsRequestSchema, () => ({
      tools: [...listed, PEOPLE_LISTED],
    }));
    server.setRequestHandler(CallToolRequestSchema, async (request) => {
      if (request.params.name === PEOPLE_TOOL)
        return Telemetry.span('mcp_chatgpt.tool_call', async (span) => {
          span.setAttr('mcp.tool', PEOPLE_TOOL);
          return lookUpPeople(request.params.arguments ?? {}, token);
        });
      const tool = toolsByName.get(request.params.name);
      if (!tool)
        throw new McpError(
          ErrorCode.InvalidParams,
          `Unknown tool ${request.params.name}`
        );
      return callTool(tool, request.params.arguments ?? {}, token);
    });
    return server;
  }

  return async function handle(request: Request): Promise<Response> {
    const { pathname } = new URL(request.url);
    if (pathname.startsWith(PROTECTED_RESOURCE_PATH))
      return Response.json(protectedResourceMetadata(config));
    if (pathname === OPENAI_APPS_CHALLENGE_PATH)
      return config.OPENAI_APPS_CHALLENGE
        ? new Response(config.OPENAI_APPS_CHALLENGE, {
            headers: { 'content-type': 'text/plain; charset=utf-8' },
          })
        : new Response('Not found', { status: 404 });
    if (pathname !== mcpPath) return new Response('Not found', { status: 404 });

    const token = bearerToken(request);
    if (!token) return unauthorized(config);

    const upstream: Upstream = { unauthorized: false };
    const offersEvents =
      (await isInitialize(request)) && (await eventsOffered(token, upstream));
    const server = mcpServer(token, upstream, offersEvents);
    const transport = new WebStandardStreamableHTTPServerTransport({
      sessionIdGenerator: undefined,
      enableJsonResponse: true,
    });
    await server.connect(transport);
    const response = await match(request.method)
      .with('POST', 'GET', 'DELETE', () => transport.handleRequest(request))
      .otherwise(() => new Response('Method not allowed', { status: 405 }));
    // JSON responses are built after every handler ran, so a refused bearer
    // is known here.
    return upstream.unauthorized ? unauthorized(config) : response;
  };
}
