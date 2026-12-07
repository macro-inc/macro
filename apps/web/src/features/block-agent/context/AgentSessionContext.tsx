/** Feature-owned session state and its provider/consumer boundary. */

import type { InteractionController } from '@app/features/agent-interactions/context/interaction';
import type {
  IssueResult,
  UndeliveredPrompt,
} from '@core/agent-session/AgentSession';
import type {
  FoldedMessage,
  SessionMetadata,
  TurnState,
} from '@service-agent-fold/generated/types';
import type {
  AgentAction,
  AgentSessionResponse,
  SessionBot,
} from '@service-agent-harness/generated/schemas';
import { type Accessor, createContext, useContext } from 'solid-js';
import type { ToolApprovalController } from '../primitives/create-tool-approval-controller';
import type { EffortSelection } from '../state/session-config';
import type { QuoteInsert } from '../ui';
import type { QueueController } from './create-queue-controller';

export type AgentSessionState = {
  /** The viewer and display-name lookup supplied by production composition. */
  userId: Accessor<string | undefined>;
  displayName: (userId: string) => string;
  /**
   * The session this block shows, absent while a just-created one's `POST`
   * is still on the wire. See `pending-session.ts`.
   */
  sessionId: Accessor<string | undefined>;
  /** The session is still being created — everything else is empty because
   *  there is nothing to show yet, not because the load failed. */
  pending: Accessor<boolean>;
  /** Unsent context from the action that opened this session. */
  initialInput?: string;
  startupError: Accessor<string | undefined>;
  /** Starts the failed create behind `startupError` again; absent when the
   *  create succeeded and a later step failed. */
  retryStartup: Accessor<(() => void) | undefined>;
  /** Session metadata, absent until the load resolves. */
  session: Accessor<AgentSessionResponse | undefined>;
  /** The bot the session runs as, absent until the fold is acquired. */
  bot: Accessor<SessionBot | undefined>;
  /** The fold's session metadata (title, model, turn, …), followed live. */
  metadata: Accessor<SessionMetadata | undefined>;
  /** The folded transcript, ordered by turn, live-following the session. */
  messages: Accessor<FoldedMessage[]>;
  /** Optional in galleries/replays; production reports actual answer rendering. */
  observeRenderedText?: (
    sessionId: string,
    turn: number,
    element: HTMLElement
  ) => (() => void) | undefined;
  loadFailed: Accessor<boolean>;
  /** The load failed because the viewer is not a participant (401/403). */
  accessDenied: Accessor<boolean>;
  /**
   * Retry can re-run the failed load. False when the create itself failed —
   * there is no session to refetch, so offering Retry would do nothing.
   */
  loadRetryable: Accessor<boolean>;
  /** Re-runs a failed load. */
  retryLoad: () => void;
  /**
   * Where the newest turn stands, as the fold reports it: the block's one
   * answer to "what is the agent doing". Every consumer — composer, working
   * line, chrome — reads this discriminant, never the transcript's tail or
   * its own record of what it posted, so the block cannot disagree with
   * itself. `idle` until the fold has loaded.
   */
  turn: Accessor<TurnState>;
  /**
   * Do something to the agent: prompt, stop, change model. The fold shows
   * the action at once and the log settles it. `undefined` while the block
   * has no session to act on.
   */
  issue: (action: AgentAction) => Promise<IssueResult> | undefined;
  /**
   * Why the last prompt could not run: the agent may not run on its
   * registered runtime. Shown in the transcript; cleared by a prompt that is
   * accepted.
   */
  runtimeRefusal: Accessor<string | undefined>;
  /**
   * Prompts sent from this tab that never reached the agent: answered as
   * sent, never confirmed. Shown at the foot of the transcript with Retry
   * and Dismiss.
   */
  undelivered: Accessor<readonly UndeliveredPrompt[]>;
  /** Send an undelivered prompt again, as a new prompt. */
  retryUndelivered: (prompt: UndeliveredPrompt) => void;
  /** Stop showing an undelivered prompt. */
  dismissUndelivered: (actionId: string) => void;
  /** Resolve only after the runtime confirms the selected model and effort. */
  selectModel: (model: string, effort?: EffortSelection) => Promise<void>;
  /**
   * Force-send one queued message: show it as sent at once, move it to the
   * front of the queue, and cancel the turn in flight so it runs next.
   * Consecutive presses all apply at once and steer in press order.
   */
  steer: (actionId: string) => void;
  /** Queued messages whose force-send the server refused; still queued. */
  steerFailed: Accessor<ReadonlySet<string>>;
  /** The live requests, and the action that answers each one. */
  interactions: InteractionController;
  /**
   * Tool calls held until the session's owner approves them, made in turns
   * somebody else prompted.
   */
  toolApprovals: ToolApprovalController;
  /**
   * The session's server-side action queue: prompts sent mid-turn wait
   * there and dispatch one per turn end. The server is the only truth —
   * nothing is queued client-side.
   */
  queue: QueueController;
  /**
   * Quote selected transcript text into the composer as a referenced paste
   * chip. No-op until the composer editor has mounted.
   */
  quoteSelection: QuoteInsert;
  /** The composer registers its quote-insert handler here on mount. */
  registerQuoteInsert: (insert: QuoteInsert | undefined) => void;
};

export const AgentSessionContext = createContext<AgentSessionState>();

export function useAgentSession(): AgentSessionState {
  const ctx = useContext(AgentSessionContext);
  if (!ctx) {
    throw new Error(
      'useAgentSession must be used within <AgentSessionProvider />'
    );
  }
  return ctx;
}

/**
 * The session state when rendered inside a block, `undefined` when a
 * transcript is shown on its own (the debug gallery, replay fixtures). For
 * parts that act on the session when they can and read as inert otherwise.
 */
export function useOptionalAgentSession(): AgentSessionState | undefined {
  return useContext(AgentSessionContext);
}
