import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import { type ErrorResponseHandler, statusError } from '@core/util/safeFetch';
import type { TraceContext } from '@macro-inc/observability';
import {
  type AI_USAGE_LIMIT_ERROR,
  readAiUsageLimitError,
} from '../ai-usage-limit';
import { getCreateComputerScreenTicketUrl } from './generated/client';
import type {
  AgentDefaultsBody,
  AgentModeChoiceResponse,
  AgentRepositoriesResponse,
  AgentRepositoryBranchesResponse,
  AgentSessionChangesPatchResponse,
  AgentSessionChangesResponse,
  AgentSessionQueueResponse,
  AgentSessionResponse,
  AnswerToolApprovalResponse,
  AppConnectedRequest,
  ArchiveCause,
  AutoArchiveOverridesBody,
  AutoArchivePreferencesBody,
  BrowserNetworkEvents,
  CodingPreferencesBody,
  ControlRequest,
  ControlResponse,
  CreateAgentSessionRequest,
  CreateAgentSessionResponse,
  DiscoverAgentCapabilitiesRequest,
  DiscoverAgentCapabilitiesResponse,
  ExecutionRecord,
  LoadAgentModelsRequest,
  LoadAgentModelsResponse,
  PreviewAgentSessionsResponse,
  PullRequestSessionsResponse,
  PullRequestsSessionsResponse,
  SandboxSize,
  SandboxSizeBody,
  ScreenTicket,
  ScreenTicketRequest,
  SessionAutoArchiveResponse,
  SessionPullRequestsResponse,
  SharePermissionV2,
  ToolApprovalAnswerDto,
  UpdateSharePermissionRequestV2,
  Voice,
  WarmAgentSessionResponse,
} from './generated/schemas';
import {
  type NO_RUNTIME_ACCESS_ERROR,
  readNoRuntimeAccessError,
} from './no-runtime-access';

export type {
  AgentDefaultsBody,
  ArchiveCause,
  AutoArchiveOverridesBody,
  AutoArchivePreferencesBody,
  CodingPreferencesBody,
  SandboxSize,
  SandboxSizeBody,
  SessionAutoArchiveResponse,
};

const agentHarnessHost = SERVER_HOSTS['agent-harness'];

/** Session endpoints return safe, user-facing errors as plain text. */
const sessionError: ErrorResponseHandler<never> = async (response) => {
  const message = response.headers.get('content-type')?.startsWith('text/plain')
    ? (await response.text()).trim()
    : '';
  return {
    code: response.status === 401 ? 'UNAUTHORIZED' : 'HTTP_ERROR',
    message:
      message === 'repository is not available to this user'
        ? 'Connect GitHub to Macro with access to the selected repository, or choose a repository your Macro account can access.'
        : message || `Agent request failed (HTTP ${response.status}).`,
  };
};

const sessionAiError: ErrorResponseHandler<
  typeof AI_USAGE_LIMIT_ERROR | typeof NO_RUNTIME_ACCESS_ERROR
> = async (response) =>
  (await readAiUsageLimitError(response)) ??
  (await readNoRuntimeAccessError(response)) ??
  (await sessionError(response));

export const PROVIDER_CREDENTIAL_REJECTED =
  'PROVIDER_CREDENTIAL_REJECTED' as const;

/**
 * Model and capability probes answer a provider refusing the caller's
 * connected credential (a Cursor team-owned service token, a revoked key) as
 * a JSON 409 whose message says what to reconnect with.
 */
const providerProbeError: ErrorResponseHandler<
  typeof PROVIDER_CREDENTIAL_REJECTED
> = async (response) => {
  if (response.status === 409) {
    try {
      const body: unknown = await response.clone().json();
      if (
        typeof body === 'object' &&
        body !== null &&
        'code' in body &&
        body.code === 'provider_credential_rejected' &&
        'message' in body &&
        typeof body.message === 'string'
      ) {
        return { code: PROVIDER_CREDENTIAL_REJECTED, message: body.message };
      }
    } catch {
      // A plain-text 409 is a disconnected runtime, not a refused credential.
    }
  }
  return statusError(response.status);
};

type ScreenTicketErrorCode =
  | 'ROLLOUT_DISABLED'
  | 'TOO_MANY_TICKETS'
  | 'TOO_MANY_SCREENS';

/** The `code` the harness puts on a refused screen ticket, if any. */
async function screenTicketBodyCode(
  response: Response
): Promise<string | undefined> {
  try {
    const body: unknown = await response.json();
    if (typeof body === 'object' && body !== null && 'code' in body) {
      return typeof body.code === 'string' ? body.code : undefined;
    }
  } catch {
    // Not JSON: a proxy's error page. The status decides.
  }
  return undefined;
}

const screenTicketError: ErrorResponseHandler<ScreenTicketErrorCode> = async (
  response
) => {
  if (
    response.status === 403 &&
    (await screenTicketBodyCode(response)) === 'rollout_disabled'
  ) {
    return {
      code: 'ROLLOUT_DISABLED',
      message: 'Computers are not enabled for this account',
    };
  }
  // The computer's screens are all in use, or (also when the body says
  // nothing) this person minted too many tickets lately.
  if (response.status === 429) {
    return (await screenTicketBodyCode(response)) === 'too_many_screens'
      ? {
          code: 'TOO_MANY_SCREENS',
          message: 'Too many screens are open for this computer',
        }
      : {
          code: 'TOO_MANY_TICKETS',
          message: 'Too many screen tickets in a short time',
        };
  }
  return statusError(response.status);
};

/** Authenticated client for controlling live agent sessions. */
export const agentHarnessServiceClient = {
  /**
   * A single-use ticket (valid 60 s) to watch or drive an agent computer's
   * screen; `screenSocketUrl` turns it into the socket that redeems it.
   */
  mintScreenTicket(
    harnessId: string,
    request: ScreenTicketRequest,
    parentSpan: TraceContext
  ) {
    return fetchWithToken<ScreenTicket, ScreenTicketErrorCode>(
      `${agentHarnessHost}${getCreateComputerScreenTicketUrl(encodeURIComponent(harnessId))}`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(request),
        errorResponseHandler: screenTicketError,
        trace: { parentSpan },
      }
    );
  },

  /** The absolute `ws(s)://` URL that redeems a screen ticket. */
  screenSocketUrl(ticket: ScreenTicket): string {
    const url = new URL(
      `${agentHarnessHost}${ticket.url}`,
      window.location.href
    );
    url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
    url.searchParams.set('ticket', ticket.ticket);
    return url.toString();
  },

  /**
   * An agent teammate's browser network changes, newest first: how its
   * browser reaches the web. Its team's owner and admins only.
   */
  browserNetworkEvents(agentUserId: string, limit: number) {
    return fetchWithToken<BrowserNetworkEvents>(
      `${agentHarnessHost}/team_agents/${encodeURIComponent(agentUserId)}/browser_network/events?limit=${limit}`
    );
  },
  /** Voices an agent teammate can speak with on calls. Team admins only. */
  voices() {
    return fetchWithToken<Voice[]>(`${agentHarnessHost}/voices`);
  },
  /** A WAV of the voice saying a fixed line; the first play bills the team. */
  voiceSample(model: string) {
    return fetchWithToken<Uint8Array>(
      `${agentHarnessHost}/voices/${encodeURIComponent(model)}/sample`
    );
  },
  preview(sessionIds: string[]) {
    return fetchWithToken<PreviewAgentSessionsResponse>(
      `${agentHarnessHost}/agent-sessions/preview`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ sessionIds }),
      }
    );
  },
  /** Probes one agent target for its current, uncached model catalog. */
  loadAgentModels(request: LoadAgentModelsRequest, signal?: AbortSignal) {
    return fetchWithToken<
      LoadAgentModelsResponse,
      typeof PROVIDER_CREDENTIAL_REJECTED
    >(`${agentHarnessHost}/agent-models/load`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(request),
      signal,
      errorResponseHandler: providerProbeError,
    });
  },

  discoverAgentCapabilities(
    request: DiscoverAgentCapabilitiesRequest,
    signal?: AbortSignal
  ) {
    return fetchWithToken<
      DiscoverAgentCapabilitiesResponse,
      typeof PROVIDER_CREDENTIAL_REJECTED
    >(`${agentHarnessHost}/agent-capabilities/discover`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(request),
      signal,
      errorResponseHandler: providerProbeError,
    });
  },

  /** Prepare a hidden, unprompted in-memory session for this browser. */
  warm(id: string, signal?: AbortSignal) {
    return fetchWithToken<WarmAgentSessionResponse>(
      `${agentHarnessHost}/agent-sessions/warm`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ id }),
        signal,
      }
    );
  },

  create(request: CreateAgentSessionRequest) {
    return fetchWithToken<
      CreateAgentSessionResponse,
      typeof AI_USAGE_LIMIT_ERROR | typeof NO_RUNTIME_ACCESS_ERROR
    >(`${agentHarnessHost}/agent-sessions`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(request),
      errorResponseHandler: sessionAiError,
    });
  },

  /** Whether the composer's Auto mode sends `prompt` to a chat or a coding agent. */
  chooseMode(prompt: string) {
    return fetchWithToken<AgentModeChoiceResponse>(
      `${agentHarnessHost}/agent-mode-choice`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ prompt }),
      }
    );
  },

  /**
   * The GitHub repositories the caller can select for a coding session, with
   * the branch each one's sessions start on by default.
   */
  listRepositories() {
    return fetchWithToken<AgentRepositoriesResponse>(
      `${agentHarnessHost}/agent-repositories`,
      { method: 'GET' }
    );
  },

  /**
   * The branches on one GitHub repository the caller can start a coding
   * session from. `repoUrl` is the canonical `https://github.com/owner/name`
   * form `listRepositories` and create-session share.
   */
  listRepositoryBranches(repoUrl: string) {
    const params = new URLSearchParams({ repoUrl });
    return fetchWithToken<AgentRepositoryBranchesResponse>(
      `${agentHarnessHost}/agent-repositories/branches?${params}`,
      { method: 'GET' }
    );
  },

  get(sessionId: string) {
    return fetchWithToken<AgentSessionResponse>(
      `${agentHarnessHost}/agent-sessions/${sessionId}`,
      { method: 'GET' }
    );
  },

  getPermissions(sessionId: string) {
    return fetchWithToken<SharePermissionV2>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/permissions`,
      { method: 'GET' }
    );
  },

  updatePermissions(
    sessionId: string,
    request: UpdateSharePermissionRequestV2
  ) {
    return fetchWithToken<SharePermissionV2>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/permissions`,
      {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(request),
        errorResponseHandler: sessionError,
      }
    );
  },

  rename(sessionId: string, name: string) {
    return fetchWithToken<Record<string, never>>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/name`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name }),
      }
    ).then((result) => result.map(() => undefined));
  },

  setArchived(sessionId: string, archived: boolean) {
    return fetchWithToken<Record<string, never>>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/archived`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ archived }),
        errorResponseHandler: sessionError,
      }
    ).then((result) => result.map(() => undefined));
  },

  /**
   * Returns the accepted action's id — which the fold stamps as `requestId`
   * on the folded message the action derives — plus whether the action went
   * out (`sent`) or waits in the session's queue (`queued`).
   */
  control(sessionId: string, request: ControlRequest) {
    return fetchWithToken<
      ControlResponse,
      typeof AI_USAGE_LIMIT_ERROR | typeof NO_RUNTIME_ACCESS_ERROR
    >(`${agentHarnessHost}/agent-sessions/${sessionId}/control`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(request),
      errorResponseHandler: sessionAiError,
    });
  },

  /** The actions waiting to dispatch in this session, oldest first. */
  queue(sessionId: string) {
    return fetchWithToken<AgentSessionQueueResponse>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/queue`,
      { method: 'GET' }
    );
  },

  /**
   * Replace a queued prompt's text before it dispatches. Answers 404
   * (`NOT_FOUND`) once the action has dispatched, 422 if the queued action
   * is not a prompt.
   */
  editQueued(sessionId: string, actionId: string, prompt: string) {
    return fetchWithToken<Record<string, never>>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/queue/${actionId}`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ prompt }),
      }
    ).then((result) => result.map(() => undefined));
  },

  /**
   * Remove a queued action before it dispatches. Answers 404 (`NOT_FOUND`)
   * once the action has dispatched — there is no un-sending.
   */
  removeQueued(sessionId: string, actionId: string) {
    return fetchWithToken<Record<string, never>>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/queue/${actionId}`,
      { method: 'DELETE' }
    ).then((result) => result.map(() => undefined));
  },

  /**
   * Run a queued action next. Moves it to the front and cancels the turn in
   * flight so it dispatches ahead of anything queued before it. Answers 404
   * (`NOT_FOUND`) once the action has dispatched.
   */
  steerQueued(sessionId: string, actionId: string) {
    return fetchWithToken<Record<string, never>>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/queue/${actionId}/steer`,
      { method: 'POST' }
    ).then((result) => result.map(() => undefined));
  },

  delete(sessionId: string) {
    return fetchWithToken<Record<string, never>>(
      `${agentHarnessHost}/agent-sessions/${sessionId}`,
      { method: 'DELETE' }
    ).then((result) => result.map(() => undefined));
  },

  getSandboxSize() {
    return fetchWithToken<SandboxSizeBody>(
      `${agentHarnessHost}/agent-sandbox-size`,
      {
        method: 'GET',
      }
    );
  },

  setSandboxSize(size: SandboxSize) {
    return fetchWithToken<SandboxSizeBody>(
      `${agentHarnessHost}/agent-sandbox-size`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ size }),
      }
    );
  },

  getCodingPreferences() {
    return fetchWithToken<CodingPreferencesBody>(
      `${agentHarnessHost}/agent-coding-preferences`,
      {
        method: 'GET',
      }
    );
  },

  setCodingPreferences(preferences: CodingPreferencesBody) {
    return fetchWithToken<CodingPreferencesBody>(
      `${agentHarnessHost}/agent-coding-preferences`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(preferences),
      }
    );
  },

  getAgentDefaults() {
    return fetchWithToken<AgentDefaultsBody>(
      `${agentHarnessHost}/agent-defaults`,
      { method: 'GET' }
    );
  },

  setAgentDefaults(defaults: AgentDefaultsBody) {
    return fetchWithToken<AgentDefaultsBody>(
      `${agentHarnessHost}/agent-defaults`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(defaults),
      }
    );
  },

  getAutoArchivePreferences() {
    return fetchWithToken<AutoArchivePreferencesBody>(
      `${agentHarnessHost}/agent-auto-archive-preferences`,
      { method: 'GET' }
    );
  },

  setAutoArchivePreferences(preferences: AutoArchivePreferencesBody) {
    return fetchWithToken<AutoArchivePreferencesBody>(
      `${agentHarnessHost}/agent-auto-archive-preferences`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(preferences),
      }
    );
  },

  /** The session's own auto-archive choices, its owner's defaults, and the archive a trigger made. */
  getSessionAutoArchive(sessionId: string) {
    return fetchWithToken<SessionAutoArchiveResponse>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/auto-archive`,
      { method: 'GET', errorResponseHandler: sessionError }
    );
  },

  /** Owner only; `null` follows the owner's default. */
  setSessionAutoArchive(
    sessionId: string,
    overrides: AutoArchiveOverridesBody
  ) {
    return fetchWithToken<AutoArchiveOverridesBody>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/auto-archive`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(overrides),
        errorResponseHandler: sessionError,
      }
    );
  },

  /**
   * The session's latest captured changes: changed files with statuses and
   * line counts, plus how the latest capture attempt went.
   */
  getCodeExecution(sessionId: string, executionId: string) {
    return fetchWithToken<ExecutionRecord>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/code-executions/${executionId}`,
      { method: 'GET', errorResponseHandler: sessionError }
    );
  },

  getChanges(sessionId: string) {
    return fetchWithToken<AgentSessionChangesResponse>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/changes`,
      { method: 'GET' }
    );
  },

  /** The unified diff behind the session's latest changeset. 404 until one exists. */
  getChangesPatch(sessionId: string) {
    return fetchWithToken<AgentSessionChangesPatchResponse>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/changes/patch`,
      { method: 'GET' }
    );
  },

  /**
   * Capture the session's changes again now. Answers at once with the state
   * as it stands; the capture lands through the `agent_session_changes`
   * realtime event.
   */
  refreshChanges(sessionId: string) {
    return fetchWithToken<AgentSessionChangesResponse>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/changes/refresh`,
      { method: 'POST' }
    );
  },

  /** The pull requests linked to a session: its agent's and any a person linked. */
  listPullRequests(sessionId: string) {
    return fetchWithToken<SessionPullRequestsResponse>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/pull-requests`,
      { method: 'GET' }
    );
  },

  /** Link the pull request at `url` to a session the caller can edit. */
  linkPullRequest(sessionId: string, url: string) {
    return fetchWithToken<Record<string, never>>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/pull-requests`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ url }),
        errorResponseHandler: sessionError,
      }
    ).then((result) => result.map(() => undefined));
  },

  /** Unlink a pull request a person linked; the agent's own stays linked. */
  unlinkPullRequest(sessionId: string, url: string) {
    return fetchWithToken<Record<string, never>>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/pull-requests?${new URLSearchParams({ url })}`,
      { method: 'DELETE', errorResponseHandler: sessionError }
    ).then((result) => result.map(() => undefined));
  },

  /**
   * The sessions linked to each pull request in `urls` (at most 100) that the
   * caller can view, with the thread each session was started from.
   */
  sessionsForPullRequests(urls: string[]) {
    return fetchWithToken<PullRequestsSessionsResponse>(
      `${agentHarnessHost}/agent-sessions/by-pull-requests`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ urls }),
      }
    );
  },

  /** The sessions linked to the pull request at `url` that the caller can view. */
  sessionsForPullRequest(url: string) {
    return fetchWithToken<PullRequestSessionsResponse>(
      `${agentHarnessHost}/agent-sessions/by-pull-request`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ url }),
      }
    );
  },

  /**
   * Answer a tool call the agent made in a turn somebody other than the
   * owner prompted. Approve and deny are the owner's; cancel is anyone's
   * with edit access. 409 once somebody already answered.
   */
  answerToolApproval(
    sessionId: string,
    approvalId: string,
    answer: ToolApprovalAnswerDto
  ) {
    return fetchWithToken<AnswerToolApprovalResponse>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/tool-approvals/${approvalId}`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ answer }),
      }
    );
  },

  /**
   * Continue the session now that its owner connected `appSlug`. The
   * harness wakes it with an `app.connected` system event, so the transcript
   * shows no prompt. 422 when the app is not actually connected.
   */
  reportAppConnected(sessionId: string, appSlug: string) {
    return fetchWithToken<
      Record<string, never>,
      typeof AI_USAGE_LIMIT_ERROR | typeof NO_RUNTIME_ACCESS_ERROR
    >(`${agentHarnessHost}/agent-sessions/${sessionId}/app-connections`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ appSlug } satisfies AppConnectedRequest),
      errorResponseHandler: sessionAiError,
    });
  },

  setSessionSandboxSize(sessionId: string, size: SandboxSize) {
    return fetchWithToken<SandboxSizeBody>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/sandbox-size`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ size }),
      }
    );
  },

  /** Live and persisted subagent runs for a parent session, newest first. */
  listSubagentRuns(sessionId: string) {
    return fetchWithToken<ListSubagentRunsResponse>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/subagents`,
      { method: 'GET' }
    );
  },

  /** Stop a running background subagent belonging to this session. */
  stopSubagentRun(sessionId: string, runId: string) {
    return fetchWithToken<SubagentRunActionResponse>(
      `${agentHarnessHost}/agent-sessions/${sessionId}/subagents/${runId}/stop`,
      { method: 'POST' }
    );
  },
};

export type SubagentMode = 'passive' | 'active';

export type SubagentRunStatus =
  | 'completed'
  | 'failed'
  | 'cancelled'
  | 'running'
  | 'needs_input';

export type SubagentArtifact = {
  kind: string;
  id: string;
  title?: string | null;
};

/** A call a subagent run holds for the owner's approval; answer it at
 * `POST /agent-sessions/{runId}/tool-approvals/{approvalId}`. */
export type SubagentPendingApproval = {
  approvalId: string;
  serverSlug: string;
  serverName: string;
  toolName: string;
  /** For a `macro-sdk` hold, the held program: `{methods, sdk, module?}`. */
  arguments: unknown;
  requestedBy?: string | null;
  approver?: string | null;
};

export type SubagentRunSnapshot = {
  runId: string;
  title: string;
  mode: SubagentMode;
  status: SubagentRunStatus;
  model: string;
  tier?: string | null;
  reasoningEffort?: string | null;
  startedAt: string;
  finishedAt?: string | null;
  toolCount: number;
  currentTool?: string | null;
  recentSteps?: string[];
  artifacts?: SubagentArtifact[];
  resultPreview?: string | null;
  /** Omitted when none wait. */
  pendingApprovals?: SubagentPendingApproval[];
};

export type ListSubagentRunsResponse = {
  runs: SubagentRunSnapshot[];
};

export type SubagentRunActionResponse = {
  runId: string;
  title: string;
  mode: SubagentMode;
  status: SubagentRunStatus;
  model: string;
  tier?: string | null;
  reasoningEffort?: string | null;
  result: string;
};
