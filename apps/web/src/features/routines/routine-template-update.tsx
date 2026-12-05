import { t } from '@app/lib/i18n';
import { TraceFlow, usePending } from '@app/observability/flow';
import { toast } from '@core/component/Toast/Toast';
import type {
  RoutineTemplateUpdate,
  ScheduledAction,
} from '@service-scheduled-action/generated/schemas';
import { createMemo, Match, Switch, untrack } from 'solid-js';
import type { ScheduleDraft } from './core/draft';
import {
  lookupValue,
  templateDraftFor,
  templateOpenState,
} from './core/template-draft';
import { draftFromTemplateUpdate } from './queries/routine-draft';
import { useRoutineQuery } from './queries/routines';
import { createTemplateUpdateSource } from './queries/template-update';
import { templateItems, useReferenceAccess } from './queries/templates';
import { RoutineNew } from './routine-new';
import { useRunnableAgents, useViewer } from './routine-template';

/**
 * A routine's template update, reviewed on the routine creation page: the
 * template's new version for its owner, with their values wherever the same
 * slot is still there. Saving updates the routine; Cancel leaves it as it is.
 */
export function RoutineTemplateUpdateReview(props: {
  scheduleId: string;
  update: RoutineTemplateUpdate;
  onDone(): void;
  onCancel(): void;
}) {
  return (
    <TraceFlow
      name="routine.template.update.review"
      attributes={{
        'routine.id': props.scheduleId,
        'routine.template_id': props.update.template.id,
        'routine.template.version': props.update.template.version,
      }}
      key={() => `${props.scheduleId}:${props.update.template.version}`}
    >
      <Review {...props} />
    </TraceFlow>
  );
}

function Review(props: {
  scheduleId: string;
  update: RoutineTemplateUpdate;
  onDone(): void;
  onCancel(): void;
}) {
  const query = useRoutineQuery(() => props.scheduleId);
  const routine = () => (query.isSuccess ? query.data : undefined);
  const access = useReferenceAccess(() => templateItems(props.update.template));
  const viewer = useViewer();
  const agents = useRunnableAgents();
  // Built once, when everything it depends on has answered: a later refetch
  // (the routine's own, or an access check's) must not remount the page.
  const draft = createMemo<
    { routine: ScheduledAction; draft: ScheduleDraft } | undefined
  >((built) => {
    if (built) return built;
    const current = routine();
    const known = access();
    const person = viewer();
    const usableAgents = agents();
    if (!current || !known || !person || usableAgents === 'pending')
      return undefined;
    return untrack(() => {
      const { template, previous } = props.update;
      const now = new Date();
      const merged = draftFromTemplateUpdate({
        routine: current,
        opened: templateDraftFor({
          template,
          viewer: person,
          access: known,
          agents: lookupValue(usableAgents),
          now,
        }),
        template,
        previous: previous ?? null,
        version: template.version,
        now,
      });
      return merged && { routine: current, draft: merged };
    });
  });
  const state = () =>
    templateOpenState({
      template: routine(),
      viewer: viewer(),
      access: access(),
      agents: agents(),
      draft: draft(),
    });
  usePending('routine.template.update.load', () => query.isPending);
  usePending(
    'routine.template.access',
    () => Boolean(routine()) && state() === 'loading'
  );
  return (
    <Switch
      fallback={
        <div class="flex size-full items-center justify-center p-3 text-sm text-ink-muted">
          {t('routineTemplates.loading')}
        </div>
      }
    >
      <Match when={query.isError}>
        <div class="flex size-full items-center justify-center p-3 text-sm text-ink-muted">
          {t('routineTemplates.routineLoadFailed')}
        </div>
      </Match>
      <Match when={state() === 'cannot_open'}>
        <div class="flex size-full items-center justify-center p-3 text-center text-sm text-ink-muted">
          {t('routineTemplates.cannotOpen')}
        </div>
      </Match>
      <Match when={draft()} keyed>
        {(opened) => (
          <RoutineNew
            template={opened.draft}
            update={{
              version: props.update.template.version,
              source: createTemplateUpdateSource(opened.routine, {
                templateId: props.update.template.id,
                version: props.update.template.version,
              }),
            }}
            onCreated={() => {
              toast.success(t('routineTemplates.updated'));
              props.onDone();
            }}
            onCancel={props.onCancel}
          />
        )}
      </Match>
    </Switch>
  );
}
