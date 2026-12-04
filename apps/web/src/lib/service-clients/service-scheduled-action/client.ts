import { SERVER_HOSTS } from '@core/constant/servers';
import {
  type FetchWithTokenErrorCode,
  fetchWithToken,
} from '@core/util/fetchWithToken';
import type { ObjectLike, ResultError } from '@core/util/result';
import { type SafeFetchInit, statusError } from '@core/util/safeFetch';
import { ok, type Result } from 'neverthrow';
import {
  type AI_USAGE_LIMIT_ERROR,
  aiUsageErrorResponseHandler,
  readAiUsageLimitError,
} from '../ai-usage-limit';
import { type ROUTINE_APPS_ERROR, readRoutineAppsError } from './routine-apps';

/** Draft failures the dialog words on its own, beside usage limits. */
export type DraftErrorCode =
  | typeof AI_USAGE_LIMIT_ERROR
  | 'PAYLOAD_TOO_LARGE'
  | 'TIMEOUT';

async function draftErrorResponseHandler(
  response: Response
): Promise<ResultError<DraftErrorCode | FetchWithTokenErrorCode>> {
  if (response.status === 413) {
    return { code: 'PAYLOAD_TOO_LARGE', message: 'Request too large' };
  }
  if (response.status === 408 || response.status === 504) {
    return { code: 'TIMEOUT', message: 'Request timed out' };
  }
  return aiUsageErrorResponseHandler(response);
}

/** Why a run didn't start: usage limits, and the routine's apps. */
export type RunErrorCode =
  | typeof AI_USAGE_LIMIT_ERROR
  | typeof ROUTINE_APPS_ERROR;

async function runErrorResponseHandler(response: Response) {
  return (
    (await readAiUsageLimitError(response)) ??
    (await readRoutineAppsError(response)) ??
    statusError(response.status)
  );
}

/** Why a background draft didn't start, beside the blocking draft's reasons. */
export type DraftJobErrorCode = DraftErrorCode | 'TOO_MANY';

async function draftJobErrorResponseHandler(
  response: Response
): Promise<ResultError<DraftJobErrorCode | FetchWithTokenErrorCode>> {
  if (response.status === 409) {
    return { code: 'TOO_MANY', message: 'Too many drafts in progress' };
  }
  return draftErrorResponseHandler(response);
}

import {
  getAcceptSuggestionUrl,
  getDismissSuggestionUrl,
  getGetSuggestionGenerationUrl,
  getListSuggestionsUrl,
  getRecordSuggestionsViewedUrl,
  getRegenerateSuggestionsUrl,
  getRestoreSuggestionUrl,
  getStopSuggestionRunUrl,
} from './generated/client';
import type {
  AcceptSuggestionRequest,
  AcceptTemplateUpdate,
  ActionConfiguration,
  ActionConfigurationUpdate,
  CatalogEntry,
  CodeUpgrade,
  Draft,
  DraftJob,
  DraftRoutineRequest,
  ExecutionRecordResponse,
  GenerationOverview,
  IgnoreTemplateUpdate,
  InProgressExecution,
  RegenerationCooldown,
  RoutineSuggestions,
  RoutineTemplate,
  RoutineTemplateUpdateResponse,
  ScheduledAction,
  ScheduledActionResponse,
  SetScheduledActionEnabled,
  ShareRoutineTemplate,
  StartDraftJobRequest,
  Suggestion,
  SuggestionChanged,
  SuggestionFeed,
  UnusableKnob,
} from './generated/schemas';
import {
  type ROUTINE_LIMIT_ERROR,
  routineLimitErrorResponseHandler,
} from './routine-limit';

/** How `POST /suggestions/regenerate` answered. */
export type RegenerateAnswer =
  | { kind: 'started' }
  | { kind: 'running' }
  | { kind: 'cooldown'; availableAt: string };

const scheduledActionHost: string = SERVER_HOSTS['scheduled-action'];

function scheduledActionFetch(
  url: string,
  init?: SafeFetchInit
): Promise<Result<void, ResultError<FetchWithTokenErrorCode>[]>>;
function scheduledActionFetch<T extends ObjectLike>(
  url: string,
  init?: SafeFetchInit
): Promise<Result<T, ResultError<FetchWithTokenErrorCode>[]>>;
function scheduledActionFetch<T extends ObjectLike = never>(
  url: string,
  init?: SafeFetchInit
):
  | Promise<Result<T, ResultError<FetchWithTokenErrorCode>[]>>
  | Promise<Result<void, ResultError<FetchWithTokenErrorCode>[]>> {
  return fetchWithToken<T>(`${scheduledActionHost}${url}`, init);
}

export const scheduledActionClient = {
  getRoutine: (id: string) =>
    scheduledActionFetch<ScheduledAction>(`/scheduled-actions/${id}`, {
      method: 'GET',
    }),
  // Include every trigger type in the routine list.
  listSchedules: async () =>
    scheduledActionFetch<ScheduledActionResponse[]>(
      '/scheduled-actions?include_events=true',
      {
        method: 'GET',
      }
    ),

  /** `suggestionId` records the routine suggestion it is saved from. */
  /**
   * The caller's active sub-routines: the routines other routines' runs
   * created, which `listSchedules` leaves out, without one-time ones that
   * have run.
   */
  listSubRoutines: async () => {
    const all = await scheduledActionFetch<ScheduledActionResponse[]>(
      '/scheduled-actions?include_events=true&include_children=true',
      { method: 'GET' }
    );
    return all.map((routines) =>
      routines.filter((routine) => routine.sub_routine)
    );
  },

  /**
   * One routine's sub-routines: the active ones and its newest finished
   * one-time ones.
   */
  listChildren: async (args: { scheduleId: string }) =>
    scheduledActionFetch<ScheduledActionResponse[]>(
      `/scheduled-actions?${new URLSearchParams({ include_events: 'true', parent: args.scheduleId })}`,
      { method: 'GET' }
    ),

  /**
   * Keep a sub-routine as the owner's own routine: it moves to the main
   * list and stops following the routine whose run created it.
   */
  detach: async (args: { scheduleId: string }) =>
    scheduledActionFetch<ScheduledAction>(
      `/scheduled-actions/${args.scheduleId}/detach`,
      { method: 'POST' }
    ),

  createSchedule: async (
    body: ActionConfiguration,
    options: { suggestionId?: string } = {}
  ) =>
    fetchWithToken<ScheduledAction, typeof ROUTINE_LIMIT_ERROR>(
      options.suggestionId
        ? `${scheduledActionHost}/scheduled-actions?${new URLSearchParams({ suggestion_id: options.suggestionId })}`
        : `${scheduledActionHost}/scheduled-actions`,
      {
        method: 'POST',
        body: JSON.stringify(body),
        errorResponseHandler: routineLimitErrorResponseHandler,
      }
    ),

  updateSchedule: async (args: {
    scheduleId: string;
    body: ActionConfigurationUpdate;
  }) =>
    fetchWithToken<ScheduledAction, typeof ROUTINE_LIMIT_ERROR>(
      `${scheduledActionHost}/scheduled-actions/${args.scheduleId}`,
      {
        method: 'PUT',
        body: JSON.stringify(args.body),
        errorResponseHandler: routineLimitErrorResponseHandler,
      }
    ),

  setEnabled: async (args: { scheduleId: string; enabled: boolean }) =>
    fetchWithToken<ScheduledAction, typeof ROUTINE_LIMIT_ERROR>(
      `${scheduledActionHost}/scheduled-actions/${args.scheduleId}/enabled`,
      {
        method: 'PUT',
        body: JSON.stringify({
          enabled: args.enabled,
        } satisfies SetScheduledActionEnabled),
        errorResponseHandler: routineLimitErrorResponseHandler,
      }
    ),

  deleteSchedule: async (args: { scheduleId: string }) => {
    const result = await scheduledActionFetch<{}>(
      `/scheduled-actions/${args.scheduleId}`,
      { method: 'DELETE' }
    );
    return result.map(() => ({ success: true }));
  },

  runNow: async (args: { scheduleId: string }) =>
    fetchWithToken<InProgressExecution, RunErrorCode>(
      `${scheduledActionHost}/scheduled-actions/${args.scheduleId}/execute`,
      { method: 'POST', errorResponseHandler: runErrorResponseHandler }
    ),

  /** Stop the run in progress; with none running, nothing changes. */
  stopRun: async (args: { scheduleId: string }) =>
    scheduledActionFetch(`/scheduled-actions/${args.scheduleId}/stop`, {
      method: 'POST',
    }),

  listHistory: async (args: { scheduleId: string }) =>
    scheduledActionFetch<ExecutionRecordResponse[]>(
      `/scheduled-actions/${args.scheduleId}/history`,
      { method: 'GET' }
    ),

  /**
   * Macro's catalog routines, with schedules in `timezone`; code steps only
   * where code can be saved.
   */
  catalog: async (args: { timezone: string }) =>
    scheduledActionFetch<CatalogEntry[]>(
      `/scheduled-actions/catalog?${new URLSearchParams({ timezone: args.timezone })}`,
      { method: 'GET' }
    ),

  /**
   * The caller's routine suggestions on every surface: AI's first, then
   * Macro's templates. 404 while suggestions are off for them.
   */
  routineSuggestions: async () =>
    scheduledActionFetch<RoutineSuggestions>('/scheduled-actions/suggestions', {
      method: 'GET',
    }),

  /** The caller isn't interested in a suggestion; it isn't suggested again. */
  dismissRoutineSuggestion: (args: { suggestionId: string }) =>
    scheduledActionFetch(
      `/scheduled-actions/suggestions/${args.suggestionId}/dismiss`,
      { method: 'POST' }
    ),

  /** Have AI draft a routine or one of its steps, its code checked as saving would. */
  draftRoutine: async (body: DraftRoutineRequest) =>
    fetchWithToken<Draft, DraftErrorCode>(
      `${scheduledActionHost}/scheduled-actions/drafts`,
      {
        method: 'POST',
        body: JSON.stringify(body),
        errorResponseHandler: draftErrorResponseHandler,
      }
    ),

  /**
   * Start drafting in the background; the answer comes once drafting is
   * under way. Sent again with the same `clientId`, it answers with the job
   * that start began.
   */
  startRoutineDraftJob: async (body: StartDraftJobRequest) =>
    fetchWithToken<DraftJob, DraftJobErrorCode>(
      `${scheduledActionHost}/scheduled-actions/draft-jobs`,
      {
        method: 'POST',
        body: JSON.stringify(body),
        errorResponseHandler: draftJobErrorResponseHandler,
      }
    ),

  /** The caller's background drafts, newest first: drafting, ready and failed. */
  listRoutineDraftJobs: async () =>
    scheduledActionFetch<DraftJob[]>('/scheduled-actions/draft-jobs', {
      method: 'GET',
    }),

  /** Cancel a background draft still drafting, or discard a finished one. */
  discardRoutineDraftJob: async (args: { draftId: string }) =>
    scheduledActionFetch(`/scheduled-actions/draft-jobs/${args.draftId}`, {
      method: 'DELETE',
    }),

  listCodeUpgrades: async (args: { scheduleId: string }) =>
    scheduledActionFetch<CodeUpgrade[]>(
      `/scheduled-actions/${args.scheduleId}/code-upgrades`,
      { method: 'GET' }
    ),

  /** The routine's entity knobs whose item its owner can't use now. */
  listUnusableItems: async (args: { scheduleId: string }) =>
    scheduledActionFetch<UnusableKnob[]>(
      `/scheduled-actions/${args.scheduleId}/unusable-items`,
      { method: 'GET' }
    ),

  getTemplate: (scheduleId: string) =>
    scheduledActionFetch<RoutineTemplate>(
      `/scheduled-actions/${scheduleId}/template`,
      { method: 'GET' }
    ),

  shareTemplate: (args: { scheduleId: string; body: ShareRoutineTemplate }) =>
    scheduledActionFetch<RoutineTemplate>(
      `/scheduled-actions/${args.scheduleId}/template`,
      { method: 'PUT', body: JSON.stringify(args.body) }
    ),

  unshareTemplate: (args: { scheduleId: string }) =>
    scheduledActionFetch(`/scheduled-actions/${args.scheduleId}/template`, {
      method: 'DELETE',
    }),

  /** `version`: the template version the body was built from. */
  activateTemplate: (args: {
    templateId: string;
    version?: number;
    body: ActionConfiguration;
  }) =>
    fetchWithToken<ScheduledAction, typeof ROUTINE_LIMIT_ERROR>(
      args.version === undefined
        ? `${scheduledActionHost}/scheduled-actions/${args.templateId}/template/activate`
        : `${scheduledActionHost}/scheduled-actions/${args.templateId}/template/activate?${new URLSearchParams({ version: String(args.version) })}`,
      {
        method: 'POST',
        body: JSON.stringify(args.body),
        errorResponseHandler: routineLimitErrorResponseHandler,
      }
    ),

  /**
   * A newer version of the template the routine was made from, for its
   * owner; `update` is null when there is none to offer.
   */
  getTemplateUpdate: (scheduleId: string) =>
    scheduledActionFetch<RoutineTemplateUpdateResponse>(
      `/scheduled-actions/${scheduleId}/template-update`,
      { method: 'GET' }
    ),

  /** Stop offering the template's `version` (and older ones). */
  ignoreTemplateUpdate: (args: {
    scheduleId: string;
    body: IgnoreTemplateUpdate;
  }) =>
    scheduledActionFetch(
      `/scheduled-actions/${args.scheduleId}/template-update/ignore`,
      { method: 'POST', body: JSON.stringify(args.body) }
    ),

  /** Update the routine to the template's `version` with `routine`. */
  acceptTemplateUpdate: (args: {
    scheduleId: string;
    body: AcceptTemplateUpdate;
  }) =>
    fetchWithToken<ScheduledAction, typeof ROUTINE_LIMIT_ERROR>(
      `${scheduledActionHost}/scheduled-actions/${args.scheduleId}/template-update/accept`,
      {
        method: 'POST',
        body: JSON.stringify(args.body),
        errorResponseHandler: routineLimitErrorResponseHandler,
      }
    ),

  /**
   * The caller's feed of suggestions. `timezone` is the IANA zone they are
   * in. With `limit`, only that many open ones, best first, and no done ones.
   */
  listSuggestions: (args: { timezone: string; limit?: number }) =>
    scheduledActionFetch<SuggestionFeed>(getListSuggestionsUrl(args), {
      method: 'GET',
    }),

  /** Take an suggestion up; a background prompt suggestion starts running. */
  /**
   * `changed` is the suggestion as it is now, when it was rewritten since the caller
   * read it: nothing was taken up.
   */
  acceptSuggestion: async (args: {
    suggestionId: string;
    body: AcceptSuggestionRequest;
  }): Promise<
    Result<{ changed?: Suggestion }, ResultError<FetchWithTokenErrorCode>[]>
  > => {
    let changed: SuggestionChanged | undefined;
    const result = await fetchWithToken<{}>(
      `${scheduledActionHost}${getAcceptSuggestionUrl(args.suggestionId)}`,
      {
        method: 'POST',
        body: JSON.stringify(args.body),
        errorResponseHandler: async (response) => {
          if (response.status === 409) {
            changed = await response.clone().json();
          }

          return statusError(response.status);
        },
      }
    );
    if (changed) return ok({ changed: changed.suggestion });

    return result.map(() => ({}));
  },

  /** Whether a generation is running, and when a refresh may be asked for. */
  suggestionGeneration: () =>
    scheduledActionFetch<GenerationOverview>(getGetSuggestionGenerationUrl(), {
      method: 'GET',
    }),

  /**
   * Ask for a fresh run of suggestions. `running` and `cooldown` are the two
   * refusals: one is under way, or one was asked for within the hour.
   */
  regenerateSuggestions: async (args: {
    timezone: string;
  }): Promise<
    Result<RegenerateAnswer, ResultError<FetchWithTokenErrorCode>[]>
  > => {
    let refusal: RegenerateAnswer | undefined;
    const result = await fetchWithToken<{}>(
      `${scheduledActionHost}${getRegenerateSuggestionsUrl(args)}`,
      {
        method: 'POST',
        errorResponseHandler: async (response) => {
          if (response.status === 409) refusal = { kind: 'running' };
          if (response.status === 429) {
            const body: RegenerationCooldown = await response.clone().json();
            refusal = { kind: 'cooldown', availableAt: body.availableAt };
          }

          return statusError(response.status);
        },
      }
    );
    if (refusal) return ok(refusal);

    return result.map(() => ({ kind: 'started' }));
  },

  /** Turn a suggestion down; one whose run is under way has it stopped. */
  dismissSuggestion: (args: { suggestionId: string }) =>
    scheduledActionFetch(getDismissSuggestionUrl(args.suggestionId), {
      method: 'POST',
    }),

  /** Take back the caller's own dismissal, within a few minutes of it. */
  restoreSuggestion: (args: { suggestionId: string }) =>
    scheduledActionFetch(getRestoreSuggestionUrl(args.suggestionId), {
      method: 'POST',
    }),

  /** Stop a suggestion's run and keep the suggestion: it is open again once the run stops. */
  stopSuggestionRun: (args: { suggestionId: string }) =>
    scheduledActionFetch(getStopSuggestionRunUrl(args.suggestionId), {
      method: 'POST',
    }),

  /**
   * The caller looked at their feed: what is proposed after this is new.
   * `keepalive` lets the call outlive a page that is closing.
   */
  recordSuggestionsViewed: (args: { keepalive?: boolean }) =>
    scheduledActionFetch(getRecordSuggestionsViewedUrl(), {
      method: 'POST',
      keepalive: args.keepalive,
    }),
};
