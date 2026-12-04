import { verifyBlockName } from '@core/constant/allBlocks';
import { throwOnErr } from '@core/util/result';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { queryClient } from '@queries/client';
import {
  getItemPreview,
  type ItemEntity,
  isAccessiblePreviewItem,
} from '@queries/preview';
import { type MutationCallbacks, withCallbacks } from '@queries/utils';
import { scheduledActionClient } from '@service-scheduled-action/client';
import type {
  ActionConfiguration,
  ActionTrigger,
  RoutineTemplate,
  RoutineTrigger,
  ScheduledAction,
} from '@service-scheduled-action/generated/schemas';
import { blockNameToItemType } from '@service-storage/itemType';
import {
  queryOptions,
  useMutation,
  useQueries,
  useQuery,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { match } from 'ts-pattern';
import type { KnobEntityType } from '../core/knobs';
import { templateShareBody } from '../core/template';
import { scheduledActionKeys } from './keys';
import { draftFromSchedule } from './routine-draft';
import { routineQueryOptions } from './routines';
import { invalidateSchedules } from './schedules';

/** A routine that isn't shared has no template: `null`, not an error. */
async function fetchTemplate(
  scheduleId: string
): Promise<RoutineTemplate | null> {
  const result = await scheduledActionClient.getTemplate(scheduleId);
  if (
    result.isErr() &&
    result.error.some((error) => error.code === 'NOT_FOUND')
  )
    return null;
  return throwOnErr(async () => result);
}

// Cached past unmount; closes over the resolved schedule id only.
export function routineTemplateQueryOptions(
  scheduleId: string | undefined,
  enabled = true
) {
  return queryOptions({
    queryKey: scheduledActionKeys.template({
      scheduleId: scheduleId ?? '__none__',
    }).queryKey,
    enabled: enabled && Boolean(scheduleId),
    queryFn: () => fetchTemplate(scheduleId!),
  });
}

export function useRoutineTemplateQuery(
  scheduleId: Accessor<string | undefined>,
  enabled: Accessor<boolean> = () => true
) {
  return useQuery(() => routineTemplateQueryOptions(scheduleId(), enabled()));
}

function setTemplate(scheduleId: string, template: RoutineTemplate | null) {
  queryClient.setQueryData(
    scheduledActionKeys.template({ scheduleId }).queryKey,
    template
  );
}

/**
 * Shares a routine as a template, or brings its template up to date with the
 * routine's saved setup. Repeating it publishes the same snapshot again.
 */
export async function publishRoutineTemplate(
  scheduleId: string
): Promise<RoutineTemplate> {
  const parent = Telemetry.captureContext();
  const [routine, shared] = await Promise.all([
    queryClient.fetchQuery(routineQueryOptions(scheduleId)),
    queryClient.fetchQuery(routineTemplateQueryOptions(scheduleId)),
  ]);
  const body = templateShareBody({
    draft: draftFromSchedule(routine),
    authorId: routine.owner,
    shared,
  });
  const template = await throwOnErr(() =>
    parent.run(() => scheduledActionClient.shareTemplate({ scheduleId, body }))
  );
  setTemplate(scheduleId, template);
  return template;
}

export function useUnshareTemplateMutation(
  callbacks?: MutationCallbacks<void, Error, { scheduleId: string }>
) {
  return useMutation(() => ({
    mutationFn: (args: { scheduleId: string }) =>
      throwOnErr(() => scheduledActionClient.unshareTemplate(args)),
    ...withCallbacks(
      { onSuccess: (_result, { scheduleId }) => setTemplate(scheduleId, null) },
      callbacks
    ),
  }));
}

export function useActivateTemplateMutation(
  callbacks?: MutationCallbacks<
    ScheduledAction,
    Error,
    {
      templateId: string;
      version?: number;
      body: ActionConfiguration;
      parentSpan?: TraceContext;
    }
  >
) {
  return useMutation(() => ({
    mutationFn: (args: {
      templateId: string;
      version?: number;
      body: ActionConfiguration;
      parentSpan?: TraceContext;
    }) =>
      (args.parentSpan ?? Telemetry.captureContext()).run(() =>
        throwOnErr(() =>
          scheduledActionClient.activateTemplate({
            templateId: args.templateId,
            version: args.version,
            body: args.body,
          })
        )
      ),
    ...withCallbacks(
      {
        onSuccess: async (_routine, { templateId }) => {
          await Promise.all([
            invalidateSchedules(),
            queryClient.invalidateQueries({
              queryKey: scheduledActionKeys.template({
                scheduleId: templateId,
              }).queryKey,
            }),
          ]);
        },
      },
      callbacks,
      (variables) => variables.parentSpan
    ),
  }));
}

// Cached past unmount; closes over the resolved item only.
function referenceAccessQueryOptions(item: ItemEntity) {
  return queryOptions({
    queryKey: scheduledActionKeys.referenceAccess({
      itemId: item.id,
      itemType: item.type ?? 'document',
    }).queryKey,
    queryFn: async () => isAccessiblePreviewItem(await getItemPreview(item)),
  });
}

/**
 * Whether the viewer can open each item a template names, keyed by item ID,
 * once every check has answered; undefined until then. An item whose check
 * failed is absent: nothing is known about it.
 */
export function useReferenceAccess(
  items: Accessor<readonly { id: string; blockName: string }[]>
): Accessor<ReadonlyMap<string, boolean> | undefined> {
  const queries = useQueries(() => ({
    queries: items().map((item) =>
      referenceAccessQueryOptions({
        id: item.id,
        type: blockNameToItemType(verifyBlockName(item.blockName)),
      })
    ),
  }));
  return () => {
    if (queries.some((query) => query.isPending)) return undefined;
    return new Map(
      items().flatMap((item, index) => {
        const query = queries[index];
        return query?.isSuccess ? [[item.id, query.data] as const] : [];
      })
    );
  };
}

/** The block a knob's kind of item opens in, for reading whether it opens. */
function knobBlockName(type: KnobEntityType): string | undefined {
  return (
    match(type)
      .returnType<string | undefined>()
      .with(
        'channel',
        'project',
        'database',
        'chat',
        'initiative',
        (block) => block
      )
      .with('document', 'task', () => 'md')
      .with('email_thread', () => 'email')
      .with('crm_company', () => 'company')
      .with('crm_contact', () => 'contact')
      // People aren't opened: the author is filled as the viewer, others stay.
      .with('user', () => undefined)
      // A kind this build doesn't know isn't checked; Create's checks are.
      .exhaustive(() => undefined)
  );
}

/** The block an event filter's items open in, by its events' kind. */
function eventBlockName(event: string | undefined): string | undefined {
  return match(event?.split('.')[0])
    .returnType<string | undefined>()
    .with('channel', 'email', 'call', (block) => block)
    .with('document', 'task', () => 'md')
    .otherwise(() => undefined);
}

/**
 * Every item of the author's a template names, to learn which the viewer
 * can open before `templateDraftFor` decides what stays: mentions, knob
 * picks and the items event triggers watch.
 */
export function templateItems(
  template: RoutineTemplate
): { id: string; blockName: string }[] {
  const items = new Map<string, string>();
  for (const variable of template.variables)
    if (variable.kind === 'item') items.set(variable.id, variable.block_name);
  if ('steps' in template.task)
    for (const step of template.task.steps)
      for (const knob of step.type === 'code' ? (step.knobs ?? []) : []) {
        if (knob.type !== 'entity' || !knob.value) continue;
        const block = knobBlockName(knob.value.type);
        if (block) items.set(knob.value.id, block);
      }
  const visit = (trigger: ActionTrigger | RoutineTrigger) => {
    if (trigger.type === 'multiple')
      for (const item of trigger.triggers) visit(item);
    if (trigger.type !== 'events') return;
    for (const filter of trigger.filters) {
      const block = eventBlockName(filter.events[0]);
      if (block) for (const id of filter.ids ?? []) items.set(id, block);
      // A project filter names projects; other task properties name options
      // or people, which everyone can use.
      if (filter.property?.definitionId === SYSTEM_PROPERTY_IDS.PROJECT)
        for (const id of filter.property.values ?? [])
          items.set(id, 'initiative');
    }
  };
  visit(template.trigger);
  return [...items].map(([id, blockName]) => ({ id, blockName }));
}
