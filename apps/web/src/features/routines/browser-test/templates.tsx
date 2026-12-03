import '@fontsource-variable/inter';
import '@app/index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { createSignal, For, type JSX, Match, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import { RoutineTriggers as TriggerList } from '../components/routine-triggers';
import { TemplateCard } from '../components/template-card';
import type { RoutineEditorSlots } from '../context/routine-slots';
import type { ScheduleDraft } from '../core/draft';
import { type Knob, withKnobValue } from '../core/knobs';
import { parseMention } from '../core/template';
import {
  templateDraftFor,
  withSuggestionsReviewed,
} from '../core/template-draft';
import { draftFromTemplateDraft } from '../queries/routine-draft';
import { RoutineDetailView } from '../views/routine-detail';
import { RoutineNewView } from '../views/routine-new';
import { ENTITY_NAMES } from './stubs/entities';
import { ACCESS, TEMPLATE, VIEWER, VIEWER_CHANNEL } from './template-data';

const params = new URLSearchParams(location.search);
document.documentElement.dataset.touchDevice = String(
  matchMedia('(pointer: coarse)').matches
);
applyTheme(params.get('theme') === 'dark' ? 'Macro Dark' : 'Macro Light');

const NOW = new Date('2026-12-03T15:00:00Z');

/** The template as the viewer opens it, before they change anything. */
function openedDraft(): ScheduleDraft {
  const draft = draftFromTemplateDraft(
    templateDraftFor({
      template: TEMPLATE,
      viewer: VIEWER,
      access: ACCESS,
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

/** Each stage of reviewing the template, as the screenshots show it. */
function stagedDraft(stage: string | null): ScheduleDraft {
  const opened = openedDraft();
  const keep = (draft: ScheduleDraft, keys: string[]) =>
    withSuggestionsReviewed(draft, keys);
  if (stage === 'filling') {
    const changed = withKnob(opened, 'tone', 'Bullet points');
    return keep(
      {
        ...changed,
        template: changed.template && {
          ...changed.template,
          suggested: changed.template.suggested.filter(
            (key) => key !== 'knob:gather:tone'
          ),
        },
      },
      ['knob:gather:days', 'knob:gather:minLength']
    );
  }
  if (stage === 'mapped') {
    const picked = withKnob(
      withKnob(opened, 'plan', { type: 'document', id: 'document-mine' }),
      'heading',
      'Launch week'
    );
    const scoped = {
      ...picked,
      triggers: picked.triggers?.map((trigger) =>
        trigger.kind === 'event'
          ? { ...trigger, ids: [VIEWER_CHANNEL] }
          : trigger
      ),
    };
    return keep(scoped, scoped.template?.suggested ?? []);
  }
  return opened;
}

/** Instructions as the editor shows them: mentions as chips. */
function Instructions(props: { initialValue: string }) {
  const parts = () =>
    props.initialValue.split(
      /(<m-(?:user|document)-mention>[\s\S]*?<\/m-(?:user|document)-mention>)/
    );
  return (
    <div class="min-h-24 rounded-xl text-[15px] leading-7 text-ink">
      <For each={parts()}>
        {(part) => {
          const tag =
            /^<m-(user|document)-mention>([\s\S]*)<\/m-\1-mention>$/.exec(part);
          const mention = tag ? parseMention(tag[1], tag[2]) : undefined;
          if (!mention) return part;
          return (
            <span class="rounded-sm bg-accent/10 px-1 font-medium text-accent">
              {mention.kind === 'user'
                ? '@'
                : mention.blockName === 'channel'
                  ? '#'
                  : ''}
              {mention.label}
            </span>
          );
        }}
      </For>
    </div>
  );
}

const SLOTS: RoutineEditorSlots = {
  PromptEditor: (props) => <Instructions initialValue={props.initialValue} />,
  ExecutionPicker: () => (
    <span class="text-sm text-ink-muted">Claude Sonnet 5.5</span>
  ),
  Triggers: (props) => (
    <TriggerList
      triggers={props.triggers}
      onChange={props.onChange}
      layout={props.layout === 'add' ? 'add' : 'rows'}
      offerEvents
      renderEventLabel={(trigger) => {
        const ids = trigger().ids;
        if (ids === undefined) return <span>Any channel</span>;
        if (!ids.length) return <span>Choose channels</span>;
        return <span>{ENTITY_NAMES[ids[0] ?? ''] ?? 'Selected channel'}</span>;
      }}
      renderEventScope={() => <span />}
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
function Created(props: { draft: ScheduleDraft }) {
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
    />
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
