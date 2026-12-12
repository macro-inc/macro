import { isApprover } from '@app/features/agent-permissions/core/permissions';
import { holdApprover } from '@app/features/agent-permissions/queries/wire';
import { t } from '@app/lib/i18n';
import { runPendingApprovals } from '@core/agent-session/subagent-pending-approvals';
import type { FetchWithTokenErrorCode } from '@core/util/fetchWithToken';
import type { ResultError } from '@core/util/result';
import type { PendingInteraction } from '@service-agent-fold/generated/types';
import type { SubagentRunSnapshot } from '@service-agent-harness/client';
import type {
  AnswerToolApprovalResponse,
  ToolApprovalAnswerDto,
} from '@service-agent-harness/generated/schemas';
import type { Result } from 'neverthrow';
import type { Accessor } from 'solid-js';
import { createStore } from 'solid-js/store';

/**
 * A tool call held until the session owner approves it: the session's own,
 * or one a subagent run of the session made in its hidden child session.
 */
export type HeldToolApproval = {
  approvalId: string;
  serverSlug: string;
  serverName: string;
  toolName: string;
  requestedBy: string | null;
  approver?: string | null;
  /** The session holding the call, which the answer goes to. */
  sessionId: string;
  /**
   * What it was called with, when the request carries it. The session's own
   * holds don't: their transcript part does.
   */
  arguments?: unknown;
  /** The subagent run that made the call, when it isn't the session's own. */
  subagent?: { runId: string; title: string };
};

export type ToolApprovalSource = {
  sessionId: Accessor<string | undefined>;
  pending: Accessor<readonly PendingInteraction[]>;
  /** The session's subagent runs, whose held calls the session answers too. */
  subagentRuns?: Accessor<readonly SubagentRunSnapshot[]>;
  /** The session's owner: the only one who may approve or decline. */
  ownerId: Accessor<string | undefined>;
  /** The viewer. */
  userId: Accessor<string | undefined>;
  /** Edit access, which is enough to cancel. */
  canEdit: Accessor<boolean | undefined>;
  onFailure: (message: string) => void;
  /** Sends an answer to the harness. */
  answer: (
    sessionId: string,
    approvalId: string,
    answer: ToolApprovalAnswerDto
  ) => Promise<
    Result<AnswerToolApprovalResponse, ResultError<FetchWithTokenErrorCode>[]>
  >;
};

export type ToolApprovalController = {
  pending: Accessor<readonly HeldToolApproval[]>;
  /**
   * The viewer may approve or decline: the session's owner, or, for a hold on
   * the agent's permissions, the approver it names.
   */
  canApprove: (request?: HeldToolApproval) => boolean;
  /** The viewer may give up waiting on the owner. */
  canCancel: Accessor<boolean>;
  answering: (approvalId: string) => boolean;
  answer: (
    approvalId: string,
    answer: ToolApprovalAnswerDto
  ) => Promise<boolean>;
};

/**
 * Answers held tool calls. Unlike a permission, the answer is not an agent
 * action: the call is held at the egress proxy, not by the agent, so it goes
 * to the proxy's own endpoint and the log reports the outcome.
 */
export function createToolApprovalController(
  source: ToolApprovalSource
): ToolApprovalController {
  const [answering, setAnswering] = createStore<
    Record<string, true | undefined>
  >({});
  // Each hold keeps one object for as long as it is held, so the card a list
  // renders for it stays mounted across polls and metadata updates. A hold
  // never changes what it asks, so only where it is held, who answers it,
  // and the run's title can make it a new object.
  let held = new Map<string, HeldToolApproval>();
  const keep = (request: HeldToolApproval, next: typeof held) => {
    const known = held.get(request.approvalId);
    const kept =
      known?.sessionId === request.sessionId &&
      known.approver === request.approver &&
      known.subagent?.title === request.subagent?.title
        ? known
        : request;
    next.set(request.approvalId, kept);
    return kept;
  };

  // The session's own holds first, then each run's, in the order the runs
  // are listed. Ids are unique across sessions, so one id names one hold.
  const pending = (): readonly HeldToolApproval[] => {
    const sessionId = source.sessionId();
    const next = new Map<string, HeldToolApproval>();
    const own = sessionId
      ? source.pending().flatMap((request) =>
          request.kind === 'tool_approval'
            ? [
                keep(
                  {
                    approvalId: request.approvalId,
                    serverSlug: request.serverSlug,
                    serverName: request.serverName,
                    toolName: request.toolName,
                    requestedBy: request.requestedBy,
                    approver: holdApprover(request),
                    sessionId,
                  },
                  next
                ),
              ]
            : []
        )
      : [];
    const fromRuns = (source.subagentRuns?.() ?? []).flatMap((run) =>
      runPendingApprovals(run).map((request) =>
        keep(
          {
            approvalId: request.approvalId,
            serverSlug: request.serverSlug,
            serverName: request.serverName,
            toolName: request.toolName,
            requestedBy: request.requestedBy ?? null,
            approver: holdApprover(request),
            sessionId: run.runId,
            arguments: request.arguments,
            subagent: { runId: run.runId, title: run.title },
          },
          next
        )
      )
    );
    held = next;
    return [...own, ...fromRuns];
  };

  const canApprove = (request?: HeldToolApproval) =>
    isApprover({
      approver: request ? holdApprover(request) : undefined,
      ownerId: source.ownerId(),
      userId: source.userId(),
    });
  const canCancel = () => source.canEdit() === true;

  const answer = async (
    approvalId: string,
    answer: ToolApprovalAnswerDto
  ): Promise<boolean> => {
    const request = pending().find(
      (candidate) => candidate.approvalId === approvalId
    );
    const allowed = answer === 'cancel' ? canCancel() : canApprove(request);
    if (!request || !allowed || answering[approvalId]) {
      return false;
    }

    setAnswering(approvalId, true);
    try {
      const result = await source.answer(request.sessionId, approvalId, answer);
      if (result.isErr()) {
        source.onFailure(
          result.error.some((error) => error.code === 'CONFLICT')
            ? t('agentPermissionsChat.alreadyAnswered')
            : t('agentPermissionsChat.answerFailed')
        );
        return false;
      }
      return true;
    } catch {
      source.onFailure(t('agentPermissionsChat.answerFailed'));
      return false;
    } finally {
      setAnswering(approvalId, undefined);
    }
  };

  return {
    pending,
    canApprove,
    canCancel,
    answering: (approvalId) => answering[approvalId] === true,
    answer,
  };
}
