import type {
  ExecutionRecord,
  WorkStatus,
} from '../../../generated/agent-harness/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { MacroEntity } from '../entity';
import type { AgentSession, SessionWorkStatus } from './agent-session';
import { type CreateReviewOptions, SessionReview } from './review';
import { presentView, type SessionView } from './view';

/** A saved code execution belonging to one agent session. */
export class CodeExecution extends MacroEntity<ExecutionRecord> {
  private constructor(
    client: MacroClient,
    id: string,
    private readonly parent: AgentSession,
  ) {
    super(client, id);
  }

  /** Construct a lazy execution handle within its owning session. */
  static byId(
    client: MacroClient,
    session: AgentSession,
    id: string,
  ): CodeExecution {
    return new CodeExecution(client, id, session);
  }

  protected async fetch(): Promise<ExecutionRecord> {
    return unwrap(
      await this.client.agentHarness.getCodeExecution({
        path: { session_id: this.parent.id, execution_id: this.id },
      }),
    );
  }

  /** Persistent UI blocks, independent of the execution lifetime. */
  readonly reviews = {
    create: (input: CreateReviewOptions) =>
      SessionReview.create(this.client, this, input),
    list: () => SessionReview.list(this.client, this),
  };

  /** Views: shown to the user at once, with nothing saved. */
  readonly views = {
    present: (view: SessionView) =>
      presentView(this.client, this.parent, view, this),
  };

  /**
   * Report where your requested work stands: working when you start, needs_you when waiting on the person, done only once everything asked is finished and verified.
   *
   * Each call adds a status, even an unchanged one; the latest is what people
   * see, so they can tell a finished reply from finished work.
   *
   * - `working`: you are doing the requested work. Report it when you start,
   *   and again whenever you pick the work back up, including when a new
   *   request arrives after `done`.
   * - `needs_you`: you cannot go on without the person (a decision, access, a
   *   credential, or a review only they can give). Also ask for it in your
   *   reply.
   * - `done`: everything asked is finished and you have checked that it works
   *   (tests pass, the pull request is open and its checks are green, the
   *   change shows where it should).
   *
   * Ending your turn is not done: while work you started is still running (a
   * build, CI, a helper agent), stay at `working`. Only this session's own
   * execution may report its status; any other credential is refused.
   *
   * @write
   * @mcp-exclude Needs the CodeExecution of a running program.
   */
  async setWorkStatus(status: WorkStatus): Promise<SessionWorkStatus> {
    return unwrap(
      await this.client.agentHarness.setAgentSessionWorkStatus({
        path: { session_id: this.parent.id },
        body: { status },
      }),
    );
  }

  /**
   * The session this execution belongs to.
   *
   * @readonly
   */
  session(): AgentSession {
    return this.parent;
  }

  /** Saved execution state. Call refresh to observe subsequent changes. */
  readonly status = this.field('status');

  /** The submitted TypeScript module source. */
  readonly source = this.field('source');

  /** Legacy bridge calls; direct HTTP executions leave this empty. */
  readonly calls = this.field('calls');

  /** Execution failure text, when present. */
  readonly error = this.field('error');

  /**
   * The program's returned JSON; preserves an explicit null result.
   *
   * @readonly
   */
  async result(): Promise<unknown> {
    return (await this.detail.get()).result;
  }

  /**
   * Reload the saved state, for example after a running execution completes.
   *
   * @readonly
   */
  async refresh(): Promise<this> {
    this.detail.clear();
    await this.detail.get();
    return this;
  }
}

/** JSON data returned to the model, plus references to independently saved UI. */
export type CodeResult = {
  data: JsonValue;
  reviews: Array<{ kind: 'email' | 'calendar'; id: string }>;
};
export type JsonValue =
  | null
  | boolean
  | number
  | string
  | JsonValue[]
  | { [key: string]: JsonValue };
