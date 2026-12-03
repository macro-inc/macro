import type {
  ConnectedAppKind,
  ConnectedApp as ConnectedAppRecord,
  ConnectedTool as ConnectedToolRecord,
  ConnectedToolResult as ConnectedToolResultRecord,
} from '../../../generated/agent-harness/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { CodeExecution } from '../agent-sessions/code-execution';
import type { Routine } from '../routines/routine';

export type { ConnectedAppKind };

/** A connected tool's answer, MCP's `CallToolResult`. */
export type ConnectedToolResult = {
  /** The tool failed or could not run; `content` says why. */
  isError: boolean;
  /** MCP content blocks, e.g. `{type: 'text', text}`. */
  content: Array<Record<string, unknown>>;
  /** Structured output, for tools that declare an output schema. */
  structuredContent?: Record<string, unknown>;
};

/**
 * @internal What an app is reached through: a session's running code
 * execution, a routine's running code step, or the person's own
 * connections (the person in Macro, or an artifact's page acting as them).
 */
type AppSource =
  | { kind: 'execution'; execution: CodeExecution }
  | { kind: 'routine'; routine: Routine }
  | { kind: 'own' };

/**
 * An app the user connected through Macro Connect (Slack, Linear, GitHub,
 * Notion, Stripe, ...) or a custom MCP server they added, reached from a
 * session's code execution or from a routine's code step. Read its tools,
 * then call one.
 */
export class ConnectedApp {
  private constructor(
    private readonly client: MacroClient,
    private readonly source: AppSource,
    /** `app` for a connected app, `custom` for a custom MCP server. */
    readonly kind: ConnectedAppKind,
    /**
     * The app's slug, e.g. `slack`, or a custom MCP server's opaque id;
     * find a custom server by `name`.
     */
    readonly key: string,
    /** Display name, e.g. `Slack`. */
    readonly name: string,
  ) {}

  /**
   * The running execution this app is reached through; `undefined` for an
   * app a routine's code step reaches.
   */
  get execution(): CodeExecution | undefined {
    return this.source.kind === 'execution' ? this.source.execution : undefined;
  }

  /** The apps `execution`'s session agent was given. */
  static async list(
    client: MacroClient,
    execution: CodeExecution,
  ): Promise<ConnectedApp[]> {
    const records = unwrap(
      await client.agentHarness.listExecutionConnectedApps({
        path: {
          session_id: execution.session().id,
          execution_id: execution.id,
        },
      }),
    );
    return records.map((record: ConnectedAppRecord) =>
      ConnectedApp.fromRecord(client, execution, record),
    );
  }

  /** The apps `routine` lists that its owner has connected. */
  static async ofRoutine(
    client: MacroClient,
    routine: Routine,
  ): Promise<ConnectedApp[]> {
    const records = unwrap(
      await client.agentHarness.listRoutineConnectedApps({
        path: { routine_id: routine.id },
      }),
    );
    return records.map(
      (record: ConnectedAppRecord) =>
        new ConnectedApp(
          client,
          { kind: 'routine', routine },
          record.kind,
          record.key,
          record.name,
        ),
    );
  }

  /**
   * The apps the person has connected, outside any session: for the person
   * in Macro and for an artifact's page acting as them.
   */
  static async mine(client: MacroClient): Promise<ConnectedApp[]> {
    const records = unwrap(await client.agentHarness.listOwnConnectedApps());
    return records.map((record: ConnectedAppRecord) =>
      ConnectedApp.own(client, record.key, record.name),
    );
  }

  /** A handle for one of the person's own apps, by its slug. */
  static own(client: MacroClient, key: string, name = key): ConnectedApp {
    return new ConnectedApp(client, { kind: 'own' }, 'app', key, name);
  }

  /** @internal A handle for an app record the harness answered. */
  static fromRecord(
    client: MacroClient,
    execution: CodeExecution,
    record: ConnectedAppRecord,
  ): ConnectedApp {
    return new ConnectedApp(
      client,
      { kind: 'execution', execution },
      record.kind,
      record.key,
      record.name,
    );
  }

  /**
   * Find tools across every app the execution's agent was given, by
   * keywords matched against tool names and descriptions, best first (at
   * most 20). `unsearched` lists apps whose tools could not be read, or not
   * within 5 seconds.
   */
  static async searchTools(
    client: MacroClient,
    execution: CodeExecution,
    query: string,
  ): Promise<{ matches: ConnectedTool[]; unsearched: ConnectedApp[] }> {
    const found = unwrap(
      await client.agentHarness.searchConnectedAppTools({
        path: {
          session_id: execution.session().id,
          execution_id: execution.id,
        },
        query: { query },
      }),
    );
    return {
      matches: found.matches.map((match) =>
        ConnectedTool.fromRecord(
          ConnectedApp.fromRecord(client, execution, match.app),
          match.tool,
        ),
      ),
      unsearched: found.unsearched.map((record) =>
        ConnectedApp.fromRecord(client, execution, record),
      ),
    };
  }

  /**
   * The tools this app serves, with each one's description and argument
   * schema. Read a tool's `inputSchema` before calling it.
   *
   * @readonly
   * @openworld
   * @mcp-exclude Needs the CodeExecution of a running program.
   */
  async tools(): Promise<ConnectedTool[]> {
    const records = await this.listTools();
    return records.map((record: ConnectedToolRecord) =>
      ConnectedTool.fromRecord(this, record),
    );
  }

  /**
   * Call this app's tool `tool` by name, with arguments matching its
   * `inputSchema`; the same as `tool.call(args)` on the tool from
   * {@link tools}. Check `isError` on the result.
   *
   * @destructive
   * @openworld
   * @mcp-exclude Needs the CodeExecution of a running program.
   */
  async call(
    tool: string,
    args: Record<string, unknown> = {},
  ): Promise<ConnectedToolResult> {
    const result = await this.callTool({ tool, arguments: args });
    // A routine's dry run answers every call with an empty result.
    return {
      isError: result.isError ?? false,
      content: result.content ?? [],
      structuredContent: result.structuredContent ?? undefined,
    };
  }

  /** The tool records this app's source answers. */
  private async listTools(): Promise<ConnectedToolRecord[]> {
    switch (this.source.kind) {
      case 'execution':
        return unwrap(
          await this.client.agentHarness.listConnectedAppTools({
            path: this.path(this.source.execution),
          }),
        );
      case 'routine':
        return unwrap(
          await this.client.agentHarness.listRoutineAppTools({
            path: { routine_id: this.source.routine.id, key: this.key },
          }),
        );
      case 'own':
        return unwrap(
          await this.client.agentHarness.listOwnAppTools({
            path: { key: this.key },
          }),
        );
    }
  }

  /** One tool call through this app's source. */
  private async callTool(body: {
    tool: string;
    arguments: Record<string, unknown>;
  }): Promise<ConnectedToolResultRecord> {
    switch (this.source.kind) {
      case 'execution':
        return unwrap(
          await this.client.agentHarness.callConnectedAppTool({
            path: this.path(this.source.execution),
            body,
          }),
        );
      case 'routine':
        return unwrap(
          await this.client.agentHarness.callRoutineAppTool({
            path: { routine_id: this.source.routine.id, key: this.key },
            body,
          }),
        );
      case 'own':
        return unwrap(
          await this.client.agentHarness.callOwnAppTool({
            path: { key: this.key },
            body,
          }),
        );
    }
  }

  /** The harness route that names this app in `execution`. */
  private path(execution: CodeExecution) {
    return {
      session_id: execution.session().id,
      execution_id: execution.id,
      kind: this.kind,
      key: this.key,
    };
  }

  /** Serialize identity only. */
  toJSON() {
    return { kind: this.kind, key: this.key, name: this.name };
  }
}

/** One tool a connected app serves. */
export class ConnectedTool {
  /** @internal */
  constructor(
    /** The app serving this tool. */
    readonly app: ConnectedApp,
    /** The tool's name on its server. */
    readonly name: string,
    /** What the server says the tool does. */
    readonly description: string | undefined,
    /** JSON Schema for the tool's arguments. */
    readonly inputSchema: Record<string, unknown>,
    /**
     * Whether the app marks the tool as one that only reads. It is the
     * app's own claim.
     */
    readonly readOnly: boolean,
  ) {}

  /** @internal A handle for a tool record the harness answered. */
  static fromRecord(
    app: ConnectedApp,
    record: ConnectedToolRecord,
  ): ConnectedTool {
    return new ConnectedTool(
      app,
      record.name,
      record.description ?? undefined,
      record.inputSchema,
      record.readOnly ?? false,
    );
  }

  /**
   * Call the tool in the user's account, with arguments matching
   * `inputSchema`. Writes take effect immediately, in the user's real
   * account. In a session turn someone other than the session's owner
   * prompted, a call as the owner waits for the owner to approve it, and a
   * declined or unanswered call comes back with `isError`; a routine's code
   * step never waits, and a call its app would have the owner confirm comes
   * back with `isError`. Check `isError` on the result: an app that is not
   * connected, or whose connection expired, answers with `isError` and text
   * telling you what to say to the user, including any connect markup to put
   * in your reply verbatim. Throws when the app is still rate limiting the
   * account after Macro paced and retried the call; the call did not run.
   *
   * @destructive
   * @openworld
   * @mcp-exclude Needs the CodeExecution of a running program.
   */
  async call(args: Record<string, unknown> = {}): Promise<ConnectedToolResult> {
    return this.app.call(this.name, args);
  }

  /** Serialize the tool's description, not its client. */
  toJSON() {
    return {
      app: this.app.toJSON(),
      name: this.name,
      description: this.description,
      inputSchema: this.inputSchema,
      readOnly: this.readOnly,
    };
  }
}
