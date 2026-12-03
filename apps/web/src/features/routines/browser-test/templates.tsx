import '@fontsource-variable/inter';
import '@app/index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { DocumentMention } from '@core/component/LexicalMarkdown/component/decorator/DocumentMention';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import type { ScheduledAction } from '@service-scheduled-action/generated/schemas';
import type { RoutineTemplateUpdate } from '@service-scheduled-action/template-update';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, For, type JSX, Match, Show, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import { RoutineTriggers as TriggerList } from '../components/routine-triggers';
import { TemplateCard } from '../components/template-card';
import { TemplateUpdateNotice } from '../components/template-update-notice';
import type { RoutineEditorSlots } from '../context/routine-slots';
import type { ScheduleDraft } from '../core/draft';
import { type Knob, withKnobValue } from '../core/knobs';
import { parseMention } from '../core/template';
import { templateDraftFor } from '../core/template-draft';
import {
  draftFromSchedule,
  draftFromTemplateDraft,
  draftFromTemplateUpdate,
  draftToCreateBody,
} from '../queries/routine-draft';
import { createTemplateUpdateSource } from '../queries/template-update';
import { createTemplateUpdateOffer } from '../template-update-offer';
import { RoutineDetailView } from '../views/routine-detail';
import { RoutineNewView } from '../views/routine-new';
import { ENTITY_NAMES } from './stubs/entities';
import { queryClient } from './stubs/query-client';
import { lastAccepted } from './stubs/template-update-client';
import {
  ACCESS,
  PRIVATE_AGENT,
  TEMPLATE,
  VIEWER,
  VIEWER_AGENT,
  VIEWER_CHANNEL,
  VIEWER_PROJECT,
} from './template-data';

const params = new URLSearchParams(location.search);

const AGENT_NAMES: Record<string, string> = {
  [PRIVATE_AGENT]: 'Launch helper',
  [VIEWER_AGENT]: 'Sam’s assistant',
};
document.documentElement.dataset.touchDevice = String(
  matchMedia('(pointer: coarse)').matches
);
applyTheme(params.get('theme') === 'dark' ? 'Macro Dark' : 'Macro Light');

const NOW = new Date('2026-12-03T15:00:00Z');

/** The template as the viewer opens it, before they change anything. */
function openedDraft(): ScheduleDraft {
  // `?access=all`: a viewer who can open every item, of a template whose
  // kickoff hasn't passed, so everything is filled in.
  const everything = params.get('access') === 'all';
  // `?steps=agent`: a template of its Ask AI step alone, which a draft keeps
  // as a single agent's instructions.
  const template =
    params.get('steps') === 'agent' && 'steps' in TEMPLATE.task
      ? {
          ...TEMPLATE,
          task: {
            ...TEMPLATE.task,
            steps: TEMPLATE.task.steps.filter((step) => step.type === 'agent'),
          },
        }
      : TEMPLATE;
  const draft = draftFromTemplateDraft(
    templateDraftFor({
      template: everything
        ? {
            ...template,
            trigger:
              template.trigger.type === 'multiple'
                ? {
                    ...template.trigger,
                    triggers: template.trigger.triggers.filter(
                      (trigger) => trigger.type !== 'once'
                    ),
                  }
                : template.trigger,
          }
        : template,
      viewer: VIEWER,
      access: everything
        ? new Map([...ACCESS].map(([id]) => [id, true]))
        : ACCESS,
      // The author's agent is one only someone who can run it keeps.
      agents: new Set(
        everything ? [PRIVATE_AGENT, VIEWER_AGENT] : [VIEWER_AGENT]
      ),
      now: NOW,
    })
  );
  if (!draft) throw new Error('The fixture template has no draft');
  return draft;
}

/** The draft with the knob `name` of the code step set to `value`. */
function withKnob(draft: ScheduleDraft, name: string, value: Knob['value']) {
  return {
    ...draft,
    steps: draft.steps?.map((step) =>
      step.kind === 'code'
        ? { ...step, knobs: withKnobValue(step.knobs, name, value) }
        : step
    ),
  };
}

/** The viewer's own channel in place of the one they couldn't open. */
function withOwnChannel(instructions: string) {
  const ownChannel = `<m-document-mention>${JSON.stringify({
    documentId: VIEWER_CHANNEL,
    documentName: 'growth-weekly',
    blockName: 'channel',
  })}</m-document-mention>`;
  return instructions.replace(
    /<m-document-mention>[^<]*"blockName":"missing"[^<]*<\/m-document-mention>/,
    ownChannel
  );
}

/**
 * Each stage of opening the template, as the screenshots show it: as opened,
 * with the viewer's own document and channel picked (`mapped`), or opened by
 * someone who can open every item it names (`?access=all`).
 */
function stagedDraft(stage: string | null): ScheduleDraft {
  const opened = openedDraft();
  if (stage !== 'mapped') return opened;
  const picked = withKnob(opened, 'plan', {
    type: 'document',
    id: 'document-mine',
  });
  return {
    ...picked,
    triggers: picked.triggers?.map((trigger) => {
      if (trigger.kind === 'schedule' && trigger.frequency === 'once')
        return { ...trigger, onceAt: '2026-12-08T15:00:00.000Z' };
      if (trigger.kind !== 'event') return trigger;
      return trigger.property
        ? {
            ...trigger,
            property: { ...trigger.property, values: [VIEWER_PROJECT] },
          }
        : { ...trigger, ids: [VIEWER_CHANNEL] };
    }),
    steps: picked.steps?.map((step) =>
      step.kind === 'agent'
        ? {
            ...step,
            target: { kind: 'agent' as const, agentId: VIEWER_AGENT },
            instructions: withOwnChannel(step.instructions),
          }
        : step
    ),
  };
}

/**
 * Instructions as the editor shows them: mentions as chips. Read once, as
 * the editor reads its initial value only when it mounts.
 */
function Instructions(props: { initialValue: string }) {
  const parts = props.initialValue.split(
    /(<m-(?:user|document)-mention>[\s\S]*?<\/m-(?:user|document)-mention>)/
  );
  return (
    <div class="min-h-24 rounded-xl text-[15px] leading-7 text-ink">
      <For each={parts}>
        {(part) => {
          const tag =
            /^<m-(user|document)-mention>([\s\S]*)<\/m-\1-mention>$/.exec(part);
          const mention = tag ? parseMention(tag[1], tag[2]) : undefined;
          if (!mention) return part;
          // The app's own placeholder for an item to pick.
          if (mention.kind === 'item' && mention.blockName === 'missing')
            return (
              <DocumentMention
                key=""
                theme={{}}
                documentId={mention.id}
                documentName={mention.label}
                blockName="missing"
              />
            );
          return (
            <span class="rounded-sm bg-accent/10 px-1 font-medium text-accent">
              {mention.kind === 'user'
                ? '@'
                : mention.blockName === 'channel'
                  ? '#'
                  : ''}
              {ENTITY_NAMES[mention.id] ?? mention.label}
            </span>
          );
        }}
      </For>
    </div>
  );
}

const SLOTS: RoutineEditorSlots = {
  PromptEditor: (props) => <Instructions initialValue={props.initialValue} />,
  // The model or agent an Ask AI step runs on, and a stand-in for the
  // picker: one choice, the viewer's own agent.
  ExecutionPicker: (props) => (
    <Show
      when={props.target.kind === 'agent' && props.target.agentId === ''}
      fallback={
        <span class="px-1 text-sm text-ink">
          {props.target.kind === 'model'
            ? 'Claude Sonnet 5.5'
            : (AGENT_NAMES[props.target.agentId] ?? 'Agent')}
        </span>
      }
    >
      <button
        type="button"
        class="px-1 text-sm underline decoration-dashed underline-offset-4"
        onClick={() => props.onChange({ kind: 'agent', agentId: VIEWER_AGENT })}
      >
        Choose an agent
      </button>
    </Show>
  ),
  Triggers: (props) => (
    <TriggerList
      triggers={props.triggers}
      onChange={props.onChange}
      layout={props.layout === 'add' ? 'add' : 'rows'}
      missing={props.missing}
      offerEvents
      renderEventLabel={(trigger) => {
        const property = trigger().property;
        if (property)
          return (
            <span>
              {property.values.length
                ? (ENTITY_NAMES[property.values[0] ?? ''] ?? 'Selected project')
                : 'Choose projects'}
            </span>
          );
        const ids = trigger().ids;
        if (ids === undefined) return <span>Any channel</span>;
        if (!ids.length) return <span>Choose channels</span>;
        return <span>{ENTITY_NAMES[ids[0] ?? ''] ?? 'Selected channel'}</span>;
      }}
      // A stand-in for the item picker: one choice, the viewer's channel.
      renderEventScope={(_trigger, change) => (
        <button
          type="button"
          class="w-full px-3 py-2 text-left text-sm"
          onClick={() => change([VIEWER_CHANNEL])}
        >
          growth-weekly
        </button>
      )}
    />
  ),
  Apps: () => null,
  ConnectApp: () => null,
  createConnectedApps: () => () => new Set<string>(),
};

function Message(props: { children: JSX.Element }) {
  return (
    <div class="h-screen overflow-y-auto bg-page p-4 text-ink sm:p-8">
      <div class="max-w-2xl text-sm">
        <p class="font-medium">Ana Ruiz</p>
        <p class="text-ink-muted">Sharing the routine I use for launch week:</p>
        {props.children}
      </div>
    </div>
  );
}

/** The viewer's new routine, as its page shows it once created. */
function Created(props: {
  draft: ScheduleDraft;
  /** A newer version of its template, offered above the page. */
  templateUpdate?: JSX.Element;
}) {
  const routine = {
    id: 'created',
    name: props.draft.name,
    appearance: props.draft.appearance,
    ownerId: VIEWER.userId,
    createdAt: NOW.toISOString(),
    enabled: true,
    nextRunAt: '2026-12-07T14:00:00Z',
    revision: 1,
    configurationKey: 'created',
    draft: props.draft,
    templateId: TEMPLATE.id,
  };
  const idle = () => false;
  return (
    <RoutineDetailView
      source={{
        routine: () => routine,
        entity: () => undefined,
        loading: idle,
        error: idle,
        readRefused: idle,
        update: async () => routine,
        run: () => {},
        runPending: idle,
        setEnabled: () => {},
        activationPending: idle,
        duplicate: () => {},
        duplicationPending: idle,
        history: () => [],
        historyLoading: idle,
        historyError: idle,
        refreshHistory: async () => undefined,
        codeReview: () => undefined,
        approveCodeUpdate: async () => {},
        codeUpdatePending: idle,
        unusableItems: () => [],
        subRoutines: () => [],
        parent: () => undefined,
        keepAsOwn: () => {},
        keepAsOwnPending: idle,
      }}
      userId={() => VIEWER.userId}
      defaultModel="anthropic/claude-sonnet-5-5"
      decisionsEnabled
      slots={{
        ...SLOTS,
        createChatMetadata: () => () => ({ status: 'unavailable' }),
        createAgentMetadata: () => () => ({ status: 'unavailable' }),
      }}
      onRename={() => {}}
      onBack={() => {}}
      onDelete={() => {}}
      onCopyPrompt={async () => true}
      onOpenTemplate={() => {}}
      onOpenRoutine={() => {}}
      onOpenRun={() => {}}
      templateUpdate={props.templateUpdate}
    />
  );
}

const ROUTINE_ID = 'routine-sam';

/** An update's draft with the viewer's own roadmap and channel. */
function filledUpdate(draft: ScheduleDraft): ScheduleDraft {
  const picked = withKnob(draft, 'roadmap', {
    type: 'document',
    id: 'document-mine',
  });
  return {
    ...picked,
    steps: picked.steps?.map((step) =>
      step.kind === 'agent'
        ? { ...step, instructions: withOwnChannel(step.instructions) }
        : step
    ),
  };
}

/** The routine the viewer made from the template's first version. */
function ownedRoutine(): ScheduledAction {
  const { template: _template, ...draft } = stagedDraft('mapped');
  return {
    ...draftToCreateBody(draft),
    name: 'Sam’s launch digest',
    run_visibility: 'unlisted',
    id: ROUTINE_ID,
    owner: VIEWER.userId,
    template_id: TEMPLATE.id,
    created_at: '2026-11-29T10:00:00Z',
    updated_at: '2026-11-29T10:00:00Z',
    configuration_revision: 1,
  };
}

/**
 * The viewer's routine and the template's new version, reviewed on the new
 * routine page; Update routine accepts it for this routine.
 */
function UpdateReview(props: {
  routine: ScheduledAction;
  update: RoutineTemplateUpdate;
  onDone(): void;
  onCancel(): void;
}) {
  const { template, previous } = props.update;
  const draft = draftFromTemplateUpdate({
    routine: props.routine,
    opened: templateDraftFor({
      template,
      viewer: VIEWER,
      access: ACCESS,
      agents: new Set([VIEWER_AGENT]),
      now: NOW,
    }),
    template,
    previous,
    version: template.version,
  });
  if (!draft) throw new Error('The fixture update has no draft');
  // `?stage=filled`: the values the update couldn't fill in, filled in.
  const opened = params.get('stage') === 'filled' ? filledUpdate(draft) : draft;
  return (
    <div class="@container/routine h-screen bg-page text-ink">
      <RoutineNewView
        updating
        storage={{ load: () => opened, save: () => {}, clear: () => {} }}
        slots={SLOTS}
        defaultModel="anthropic/claude-sonnet-5-5"
        decisionsEnabled
        CreatedItem={() => null}
        nameOf={(id) => ENTITY_NAMES[id] ?? 'Someone'}
        source={createTemplateUpdateSource(props.routine, {
          templateId: template.id,
          version: template.version,
        })}
        onCreated={props.onDone}
        onCancel={props.onCancel}
      />
    </div>
  );
}

/**
 * The viewer's routine page with its template's update offered (the real
 * offer over in-memory routes), the review it opens, and the page again once
 * the update is accepted.
 */
function UpdateFixture() {
  const [routine, setRoutine] = createSignal(ownedRoutine());
  const [reviewing, setReviewing] = createSignal<RoutineTemplateUpdate>();
  const offer = createTemplateUpdateOffer(
    () => ROUTINE_ID,
    () => ({ ownerId: VIEWER.userId, templateId: TEMPLATE.id }),
    () => VIEWER.userId
  );
  return (
    <Switch>
      <Match when={reviewing()} keyed>
        {(update) => (
          <UpdateReview
            routine={routine()}
            update={update}
            onDone={() => {
              const saved = lastAccepted();
              if (saved) setRoutine(saved);
              setReviewing(undefined);
            }}
            onCancel={() => setReviewing(undefined)}
          />
        )}
      </Match>
      <Match when={!reviewing()}>
        <Show when={draftFromSchedule(routine())} keyed>
          {(draft) => (
            <div class="@container/routine h-screen bg-page text-ink">
              <Created
                draft={{ ...draft, name: routine().name }}
                templateUpdate={
                  <Show when={offer.update()}>
                    {(update) => (
                      <TemplateUpdateNotice
                        templateName={update().template.name}
                        onReview={() => setReviewing(update())}
                        onIgnore={() => offer.ignore(update())}
                      />
                    )}
                  </Show>
                }
              />
            </div>
          )}
        </Show>
      </Match>
    </Switch>
  );
}

function Draft() {
  const [created, setCreated] = createSignal<ScheduleDraft>();
  const initial = stagedDraft(params.get('stage'));
  let current = initial;
  return (
    <div class="@container/routine h-screen bg-page text-ink">
      <Switch>
        <Match when={created()}>{(draft) => <Created draft={draft()} />}</Match>
        <Match when={!created()}>
          <RoutineNewView
            storage={{
              load: () => initial,
              save: (draft) => {
                current = draft;
              },
              clear: () => {},
            }}
            slots={SLOTS}
            defaultModel="anthropic/claude-sonnet-5-5"
            decisionsEnabled
            CreatedItem={() => null}
            nameOf={(id) => ENTITY_NAMES[id] ?? 'Someone'}
            source={{
              pending: () => false,
              create: async (draft) => {
                current = draft;
                // What the app would post, for the suite to read.
                Object.assign(window, {
                  posted: JSON.stringify(draftToCreateBody(draft)),
                });
                return 'created';
              },
            }}
            onCreated={() => {
              const { template: _template, ...routine } = current;
              setCreated({ ...routine, id: 'created' });
            }}
            onCancel={() => {}}
          />
        </Match>
      </Switch>
    </div>
  );
}

render(
  () => (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <Fixture />
      </PosthogProvider>
    </AnalyticsContextProvider>
  ),
  document.getElementById('root')!
);

function Fixture() {
  if (params.get('view') === 'update')
    return (
      <QueryClientProvider client={queryClient}>
        <UpdateFixture />
        <ToastRegion />
      </QueryClientProvider>
    );
  return params.get('view') === 'card' ? (
    <Message>
      <TemplateCard
        name={TEMPLATE.name}
        description={TEMPLATE.description}
        authorName="Ana Ruiz"
        triggers={[
          'Every Monday at 9:00 AM',
          'When you are mentioned in a channel',
        ]}
        activeCount={TEMPLATE.active_count}
        own={params.get('own') === '1'}
        onView={() => {}}
      />
    </Message>
  ) : (
    <Draft />
  );
}
