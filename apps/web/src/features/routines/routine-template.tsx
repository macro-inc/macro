import { openAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { useDefaultTimeZoneState } from '@app/features/calendar-time-zone/calendar-time-zone';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { TraceFlow, usePending } from '@app/observability/flow';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { ForwardToChannel } from '@core/component/ForwardToChannel';
import { toast } from '@core/component/Toast/Toast';
import {
  enableRoutineSharing,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import { useEmail, useUserId } from '@core/context/user';
import { getDisplayName } from '@core/user/displayName';
import { tryMacroId } from '@core/user/macroId';
import { writeClipboardData } from '@core/util/dataTransfer';
import { fireAndForget } from '@core/util/fireAndForget';
import { buildSimpleEntityUrl } from '@core/util/url';
import { Telemetry } from '@macro-inc/observability';
import type { ActionTrigger } from '@service-scheduled-action/generated/schemas';
import { type ManagedDialogProps, openDialog } from '@ui';
import {
  type Accessor,
  type ComponentProps,
  createEffect,
  createMemo,
  createSignal,
  type getOwner,
  Match,
  on,
  Show,
  Switch,
  untrack,
} from 'solid-js';
import { createAgentRosterSource } from '../agents-view/queries/agent-roster-source';
import { RoutineDetailSkeleton } from './components/routine-skeletons';
import { TemplateCard } from './components/template-card';
import type { ScheduleDraft } from './core/draft';
import { describeTrigger } from './core/routine-triggers';
import {
  lookupValue,
  type TemplateLookup,
  type TemplateViewer,
  templateDraftFor,
  templateOpenState,
} from './core/template-draft';
import { draftFromTemplateDraft } from './queries/routine-draft';
import { parseRoutineTriggers } from './queries/routine-trigger-mapping';
import {
  publishRoutineTemplate,
  templateItems,
  useReferenceAccess,
  useRoutineTemplateQuery,
  useUnshareTemplateMutation,
} from './queries/templates';
import { RoutineNew } from './routine-new';
import { ShareRoutineDialog } from './views/share-template-dialog';

function triggerLines(trigger: ActionTrigger): string[] {
  return (parseRoutineTriggers(trigger) ?? []).map(describeTrigger);
}

/**
 * Who opens a template; undefined until their account and their time zone
 * have loaded, since the draft's schedules take that zone.
 */
function useViewer(): Accessor<TemplateViewer | undefined> {
  const userId = useUserId();
  const email = useEmail();
  const zone = useDefaultTimeZoneState();
  const defaultTimeZone = zone.timeZone;
  return () => {
    const id = userId();
    const address = email();
    if (!id || !address || !zone.known()) return undefined;
    return {
      userId: id,
      email: address,
      displayName: getDisplayName(tryMacroId(id)) || undefined,
      timezone: defaultTimeZone(),
    };
  };
}

/**
 * A shared routine opened by someone other than its owner: the routine
 * creation page, prefilled from its template for them. Creating it
 * activates the template.
 */
export function RoutineFromTemplate(props: {
  scheduleId: string;
  onCreated(routineId: string): void;
  onCancel(): void;
}) {
  const sharing = useFeatureFlag(enableRoutineSharing);
  return (
    <Show
      when={sharing().enabled}
      fallback={
        <Show
          when={!sharing().loading}
          fallback={<RoutineDetailSkeleton label="Loading routine template" />}
        >
          <div class="flex size-full items-center justify-center p-3 text-center text-sm text-ink-muted">
            Routine sharing is unavailable.
          </div>
        </Show>
      }
    >
      <TraceFlow
        name="routine.template.draft"
        attributes={{ 'routine.template_id': props.scheduleId }}
        key={() => props.scheduleId}
      >
        <EnabledRoutineFromTemplate {...props} />
      </TraceFlow>
    </Show>
  );
}

function EnabledRoutineFromTemplate(props: {
  scheduleId: string;
  onCreated(routineId: string): void;
  onCancel(): void;
}) {
  const query = useRoutineTemplateQuery(() => props.scheduleId);
  const template = () => (query.isSuccess ? query.data : undefined);
  const access = useReferenceAccess(() => {
    const current = template();
    return current ? templateItems(current) : [];
  });
  const viewer = useViewer();
  // The agents the viewer's own agent picker offers.
  const roster = createAgentRosterSource();
  const agents = (): TemplateLookup<ReadonlySet<string>> => {
    if (roster.loading()) return 'pending';
    if (roster.error()) return 'failed';
    return new Set(roster.roster().flatMap((agent) => agent.botId ?? []));
  };
  // Built once, when everything it depends on has answered: a later refetch
  // (activation's own, or an access check's) must not remount the page.
  const draft = createMemo<ScheduleDraft | undefined>((built) => {
    if (built) return built;
    const current = template();
    const known = access();
    const person = viewer();
    const usableAgents = agents();
    if (!current || !known || !person || usableAgents === 'pending')
      return undefined;
    return untrack(() =>
      draftFromTemplateDraft(
        templateDraftFor({
          template: current,
          viewer: person,
          access: known,
          agents: lookupValue(usableAgents),
          now: new Date(),
        })
      )
    );
  });
  const state = () =>
    templateOpenState({
      template: template(),
      viewer: viewer(),
      access: access(),
      agents: agents(),
      draft: draft(),
    });
  usePending('routine.template.load', () => query.isPending);
  usePending(
    'routine.template.access',
    () => Boolean(template()) && state() === 'loading'
  );
  return (
    <Switch
      fallback={<RoutineDetailSkeleton label="Loading routine template" />}
    >
      <Match when={query.isError}>
        <div class="flex size-full items-center justify-center p-3 text-sm text-ink-muted">
          Unable to load this routine. Please try again.
        </div>
      </Match>
      <Match when={query.isSuccess && !template()}>
        <div class="flex size-full items-center justify-center p-3 text-center text-sm text-ink-muted">
          This routine belongs to someone else and isn't shared as a template.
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
            template={opened}
            onCreated={props.onCreated}
            onCancel={props.onCancel}
          />
        )}
      </Match>
    </Switch>
  );
}

/** A routine as a mention in a message, which renders its template card. */
function routineReference(routineId: string, name: string) {
  const data = JSON.stringify({
    documentId: routineId,
    documentName: name,
    blockName: 'routine',
  });
  return {
    markdown: `<m-document-mention>${data}</m-document-mention>`,
    mention: { entity_type: 'automation', entity_id: routineId },
  };
}

/** The owner's Share menu for one of their routines. */
function ShareRoutine(
  props: ManagedDialogProps & { routineId: string; name: string }
) {
  const query = useRoutineTemplateQuery(() => props.routineId);
  const template = () => (query.isPending ? undefined : (query.data ?? null));
  const unshare = useUnshareTemplateMutation();
  const [publishing, setPublishing] = createSignal(false);
  const [sendForm, setSendForm] = createSignal<{
    canSubmit(): boolean;
    submit(): void;
  }>();

  // Every send and copy publishes the routine's current setup first.
  async function publish(source: 'send' | 'link') {
    setPublishing(true);
    try {
      await Telemetry.span('routine.template.share', async (span) => {
        span.setAttr('routine.id', props.routineId);
        span.setAttr('routine.template.source', source);
        try {
          await publishRoutineTemplate(props.routineId);
        } catch (cause) {
          span.error('Sharing the routine failed');
          throw cause;
        }
      });
    } finally {
      setPublishing(false);
    }
  }

  /** The dialog's Copy Link button confirms in place; failures toast. */
  async function copyLink() {
    try {
      await publish('link');
    } catch {
      toast.failure('Could not share this routine');
      return false;
    }
    const url = buildSimpleEntityUrl({ type: 'routine', id: props.routineId });
    if (await writeClipboardData({ 'text/plain': url })) return true;
    toast.alert('Could not copy the link');
    return false;
  }

  async function stopSharing() {
    try {
      await unshare.mutateAsync({ scheduleId: props.routineId });
    } catch {
      toast.failure('Could not stop sharing', { subtext: 'Please try again' });
    }
  }

  return (
    <ShareRoutineDialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      name={props.name}
      template={template()}
      pending={publishing() || unshare.isPending}
      onCopyLink={copyLink}
      onStopSharing={() => fireAndForget(stopSharing(), 'routines')}
      sendAction={sendForm()}
      send={
        <ForwardToChannel
          name={props.name}
          entity={{ entity_type: 'automation', entity_id: props.routineId }}
          inlineReference={routineReference(props.routineId, props.name)}
          prepareChannel={() => publish('send')}
          onSubmit={() => props.onOpenChange(false)}
          onCancel={() => props.onOpenChange(false)}
          ref={(form) =>
            setSendForm({
              canSubmit: form.canSubmit,
              submit: form.handleSubmit,
            })
          }
        />
      }
    />
  );
}

/** Opens the Share menu for a routine the viewer owns. */
export function openShareRoutineDialog(
  routine: { routineId: string; name: string },
  owner: ReturnType<typeof getOwner>
) {
  if (!isFeatureEnabled(enableRoutineSharing)) return;
  return openDialog<ComponentProps<typeof ShareRoutine>>(
    (props) => {
      const sharing = useFeatureFlag(enableRoutineSharing);
      createEffect(
        on(sharing, (flag) => {
          if (!flag.loading && !flag.enabled) props.onOpenChange(false);
        })
      );
      return (
        <Show when={sharing().enabled}>
          <ShareRoutine {...props} />
        </Show>
      );
    },
    routine,
    {
      owner,
      key: `share-template-${routine.routineId}`,
    }
  );
}

/**
 * The card under a message that mentions a shared routine. Nothing renders
 * for a routine that isn't shared as a template. Its button opens the
 * routine's page: the template as a new routine to review for anyone else,
 * the routine itself for its author.
 */
export function RoutineTemplateCard(props: { routineId: string }) {
  const layout = useSplitLayout();
  const userId = useUserId();
  const query = useRoutineTemplateQuery(() => props.routineId);
  return (
    <Show when={query.isSuccess ? query.data : undefined}>
      {(template) => (
        <TemplateCard
          name={template().name}
          description={template().description}
          authorName={
            getDisplayName(tryMacroId(template().author)) ||
            t('routineTemplates.someone')
          }
          triggers={triggerLines(template().trigger)}
          activeCount={template().active_count}
          own={template().author === userId()}
          onView={() =>
            openAgentsPage(layout, 'routines', { routineId: template().id })
          }
        />
      )}
    </Show>
  );
}
