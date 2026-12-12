import { useFeatureFlag } from '@app/lib/analytics/posthog';
import {
  enableEmailLabeledTrigger,
  enableEventRoutines,
  enableTaskDateTriggers,
} from '@core/constant/featureFlags';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { Skeleton } from '@ui/components/Skeleton';
import { createMemo, Show, Suspense } from 'solid-js';
import { RoutineEventCondition } from './components/routine-event-condition';
import { RoutineGithubConnect } from './components/routine-github-connect';
import { RoutineGithubSettings } from './components/routine-github-settings';
import { RoutinePayloadTests } from './components/routine-payload-tests';
import { RoutineTriggers as TriggerList } from './components/routine-triggers';
import {
  type EventTriggerDraft,
  eventScopeKind,
  type RoutineEventName,
  type RoutineTriggerDraft,
  taskTriggerProperty,
  withPropertyValues,
} from './core/routine-triggers';
import { createGithubConnection } from './queries/github-link';
import { createGithubRepositoryOptions } from './queries/github-repositories';
import {
  createLabelInboxPruner,
  RoutineEmailLabels,
  RoutineEmailLabelsLabel,
} from './routine-email-labels';
import {
  RoutineInboxesLabel,
  RoutineInboxPicker,
} from './routine-event-inboxes';
import {
  RoutineEventPropertyValues,
  RoutineEventValueLabel,
} from './routine-event-property';
import {
  RoutineEventScope,
  RoutineEventScopeLabel,
} from './routine-event-scope';

/** The Macro entity kind a trigger narrows to; GitHub has none. */
function entityKind(trigger: EventTriggerDraft) {
  const kind = eventScopeKind(trigger);
  return kind === 'GITHUB' ? undefined : kind;
}

function RepositoryScopeLabel(props: { trigger: EventTriggerDraft }) {
  const label = () => {
    const repositories = props.trigger.github?.repositories ?? [];
    if (!repositories.length) return 'All repositories';
    if (repositories.length > 1) return `${repositories.length} repositories`;
    return repositories[0];
  };
  return <span>{label()}</span>;
}

const EMAIL_LABELED: RoutineEventName[] = ['email.labeled'];
const TASK_DATES: RoutineEventName[] = ['task.due', 'task.starting'];
const TASK_STARTING: RoutineEventName[] = ['task.starting'];

export function RoutineTriggers(props: {
  triggers: RoutineTriggerDraft[];
  onChange: (triggers: RoutineTriggerDraft[]) => void;
  layout?: 'rows' | 'add' | 'inline';
  /** Triggers, by id, missing a value they need before creating. */
  missing?: readonly string[];
}) {
  const eventRoutines = useFeatureFlag(enableEventRoutines);
  const emailLabels = useFeatureFlag(enableEmailLabeledTrigger);
  const taskDates = useFeatureFlag(enableTaskDateTriggers);
  const startDates = useStartDateEnabled();
  // "Task starts" also waits for start dates, which people can't set without
  // their flag.
  const hiddenEvents = createMemo(() => [
    ...(emailLabels().enabled ? [] : EMAIL_LABELED),
    ...(taskDates().enabled ? [] : TASK_DATES),
    ...(taskDates().enabled && !startDates() ? TASK_STARTING : []),
  ]);
  // A label in an inbox the trigger stopped watching never fires.
  const pruneLabels = createLabelInboxPruner(() => props.triggers);
  const change = (triggers: RoutineTriggerDraft[]) =>
    props.onChange(pruneLabels(triggers));
  const github = createGithubConnection();
  const repositories = createGithubRepositoryOptions(
    () =>
      github().linked === true &&
      props.triggers.some(
        (trigger) =>
          trigger.kind === 'event' && trigger.events.includes('github')
      )
  );
  const connect = (message: string) => (
    <RoutineGithubConnect
      message={message}
      connecting={github().connecting}
      onConnect={() => github().connect()}
    />
  );
  // A GitHub trigger saved without a linked account never runs; say so
  // where the routine is reviewed, not only inside the trigger's panel.
  const needsGithub = () =>
    github().linked === false &&
    props.triggers.some(
      (trigger) => trigger.kind === 'event' && trigger.events.includes('github')
    );
  return (
    <>
      <Show when={needsGithub()}>
        {connect(
          'Connect your GitHub account so this routine can run on GitHub events.'
        )}
      </Show>
      <TriggerList
        triggers={props.triggers}
        onChange={change}
        layout={props.layout === 'add' ? 'add' : 'rows'}
        missing={props.missing}
        offerEvents={eventRoutines().enabled}
        hiddenEvents={hiddenEvents()}
        renderEventGroup={(group, options) => (
          <Show
            when={group !== 'GitHub' || github().linked !== false}
            fallback={connect(
              'Connect your GitHub account to run this routine on GitHub events.'
            )}
          >
            {options()}
          </Show>
        )}
        renderEventCondition={(trigger, onChange) => (
          <RoutineEventCondition trigger={trigger()} onChange={onChange} />
        )}
        renderInboxPicker={(inboxes, onChange) => (
          <RoutineInboxPicker inboxes={inboxes} onChange={onChange} />
        )}
        renderInboxesLabel={(inboxes) => (
          <RoutineInboxesLabel inboxes={inboxes} />
        )}
        renderEventSettings={(trigger, onChange) => (
          <>
            <Show when={trigger().events.includes('email.labeled')}>
              <RoutineEmailLabels
                labels={trigger().labels ?? []}
                inboxes={trigger().inboxes}
                onChange={(labels) =>
                  onChange({ labels: labels.length ? labels : undefined })
                }
              />
            </Show>
            <Show when={taskTriggerProperty(trigger())}>
              {(property) => (
                <RoutineEventPropertyValues
                  property={property()}
                  values={trigger().property?.values ?? []}
                  onChange={(values) =>
                    onChange({
                      property: withPropertyValues(
                        trigger(),
                        property().definitionId,
                        values
                      ).property,
                    })
                  }
                />
              )}
            </Show>
            <Show when={trigger().github}>
              {(selector) => (
                <Show
                  when={github().linked !== false}
                  fallback={connect(
                    'GitHub isn’t connected, so this trigger can’t run. Connect it to turn the routine on.'
                  )}
                >
                  <RoutineGithubSettings
                    selector={selector()}
                    repositories={repositories()}
                    onChange={(github) => onChange({ github })}
                  />
                  <RoutinePayloadTests
                    tests={trigger().match ?? []}
                    onChange={(match) => onChange({ match })}
                  />
                </Show>
              )}
            </Show>
          </>
        )}
        renderEventLabel={(trigger) => (
          <Show
            when={!trigger().events.includes('email.labeled')}
            fallback={
              <RoutineEmailLabelsLabel labels={trigger().labels ?? []} />
            }
          >
            <Show
              when={entityKind(trigger())}
              fallback={<RepositoryScopeLabel trigger={trigger()} />}
            >
              {(kind) => (
                <Suspense
                  fallback={
                    <Skeleton.Root
                      label="Loading selected items"
                      class="inline-flex"
                    >
                      <Skeleton.Line size="sm" width={80} />
                    </Skeleton.Root>
                  }
                >
                  <Show when={taskTriggerProperty(trigger())}>
                    {(property) => (
                      <RoutineEventValueLabel
                        property={property()}
                        values={trigger().property?.values ?? []}
                      />
                    )}
                  </Show>
                  <RoutineEventScopeLabel
                    kind={kind()}
                    ids={trigger().ids}
                    events={trigger().events}
                  />
                </Suspense>
              )}
            </Show>
          </Show>
        )}
        renderEventScope={(trigger, onChange) => (
          <Show when={entityKind(trigger())}>
            {(kind) => (
              <RoutineEventScope
                kind={kind()}
                ids={trigger().ids}
                onChange={onChange}
              />
            )}
          </Show>
        )}
      />
    </>
  );
}
