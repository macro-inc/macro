import type { ResultError } from '@core/util/result';
import type {
  ActionConfigurationUpdate,
  ScheduledAction,
} from '@service-scheduled-action/generated/schemas';
import type { RoutineTemplateUpdate } from '@service-scheduled-action/template-update';
import { err, ok, type Result } from 'neverthrow';
import { TEMPLATE_UPDATE, VIEWER } from '../template-data';

/**
 * The scheduler's template update routes, answered in memory for the
 * fixture: `?update=none` offers nothing (no newer version, or the one
 * offered was ignored), `?ignore=fail` refuses Ignore. Every call is kept in
 * `window.templateUpdateCalls` for the suite to read.
 */
const params = new URLSearchParams(location.search);
let offered: RoutineTemplateUpdate | null =
  params.get('update') === 'none' ? null : TEMPLATE_UPDATE;
let accepted: ScheduledAction | undefined;

function record(call: string, body?: unknown) {
  const calls: unknown[] = Reflect.get(window, 'templateUpdateCalls') ?? [];
  Reflect.set(window, 'templateUpdateCalls', [...calls, { call, body }]);
}

function refused(): ResultError[] {
  return [{ code: 'SERVER_ERROR', message: 'Refused' }];
}

/** The routine the last accept saved. */
export function lastAccepted() {
  return accepted;
}

export const scheduledActionClient = {
  getTemplateUpdate: async (
    scheduleId: string
  ): Promise<
    Result<{ update: RoutineTemplateUpdate | null }, ResultError[]>
  > => {
    record('get', { scheduleId });
    return ok({ update: offered });
  },
  ignoreTemplateUpdate: async (args: {
    scheduleId: string;
    body: { version: number };
  }): Promise<Result<void, ResultError[]>> => {
    record('ignore', args.body);
    if (params.get('ignore') === 'fail') return err(refused());
    offered = null;
    return ok(undefined);
  },
  acceptTemplateUpdate: async (args: {
    scheduleId: string;
    body: { version: number; routine: ActionConfigurationUpdate };
  }): Promise<Result<ScheduledAction, ResultError[]>> => {
    record('accept', args.body);
    offered = null;
    accepted = {
      ...args.body.routine,
      description: args.body.routine.description ?? undefined,
      id: args.scheduleId,
      owner: VIEWER.userId,
      enabled: true,
      run_visibility: args.body.routine.run_visibility ?? 'unlisted',
      template_id: TEMPLATE_UPDATE.template.id,
      created_at: '2026-11-29T10:00:00Z',
      updated_at: '2026-12-03T15:00:00Z',
      configuration_revision: 2,
    };
    return ok(accepted);
  },
  // A template update never creates a routine; the suite checks none was.
  createSchedule: async () => {
    record('create');
    return err(refused());
  },
  activateTemplate: async () => {
    record('create');
    return err(refused());
  },
};
