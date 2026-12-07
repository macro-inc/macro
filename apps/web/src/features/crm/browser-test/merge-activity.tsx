import '@fontsource-variable/inter';
import '@app/index.css';
import { EntityIcon } from '@core/component/EntityIcon';
import type { PropertyDefinitionDomain } from '@property/types';
import type { Client } from '@urql/core';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import {
  type ActivityContext,
  ActivityContextProvider,
} from '../../activity/context/activity-context';
import { collapseRuns } from '../../activity/core/collapse-runs';
import type {
  ActivityDisplayEntityType,
  ActivityEvent,
} from '../../activity/core/event';
import { createValuesBelow } from '../../activity/primitives/values-below';
import { decodeEntityType } from '../../activity/queries/decode';
import { ActivityTimelineRow } from '../../activity/views/activity-timeline-row';
import { ReadyActivityList } from '../../activity/views/entity-activity-section';
import { applyTheme } from '../../theme/utils/themeUtils';

// A person's Activity as their details panel shows it, at the panel's width:
// a merge of a namesake, whose line and dropped value name the address that
// tells them apart, two changes to a property with a long name, four picks
// that leave a multi-select with four long options, and one option added to
// another. Below it, the property changes as the full Activity screen lists
// them, on a wider line that names the person, with two changes to a
// property since deleted and a merge into a company that names the company, then the same screen in a narrow split, then a
// change on a person whose whole name is shorter than a cut one, then as an
// AI tool card lists them, without the actor. The records come in as the
// service sends them, so the screen names them only if it reads their types.
applyTheme('Macro Light');

const person = decodeEntityType('CRM_CONTACT');
const company = decodeEntityType('CRM_COMPANY');
document.documentElement.dataset.touchDevice = String(
  matchMedia('(pointer: coarse)').matches
);

const merge: ActivityEvent = {
  id: 'event-merge',
  actorId: 'user-a',
  entityId: 'contact-kept',
  entityType: person,
  occurredAt: new Date(Date.now() - 60_000).toISOString(),
  action: {
    kind: 'record-merged',
    merged: [
      {
        id: 'contact-namesake',
        name: 'Robin Okafor (r.okafor.namesake@mail.example.com)',
      },
    ],
    dropped: [
      {
        property: 'stage',
        record: 'contact-namesake',
        value: { type: 'String', value: 'Qualified lead' },
      },
    ],
  },
};

const companyMerge: ActivityEvent = {
  id: 'event-company-merge',
  actorId: 'user-a',
  entityId: 'company-kept',
  entityType: company,
  occurredAt: new Date(Date.now() - 240_000).toISOString(),
  action: {
    kind: 'record-merged',
    merged: [{ id: 'company-old', name: 'Old Co' }],
    dropped: [],
  },
};

const pointsChange = (
  id: string,
  value: number,
  ago: number,
  property = 'expected-points',
  entityId = 'contact-kept'
) =>
  ({
    id,
    actorId: 'user-a',
    entityId,
    entityType: person,
    occurredAt: new Date(Date.now() - ago).toISOString(),
    action: {
      kind: 'property-changed',
      property,
      from: undefined,
      to: { type: 'Number', value },
    },
  }) satisfies ActivityEvent;

const REGIONS = [
  'North America enterprise accounts',
  'Europe and Middle East mid-market',
  'Asia Pacific channel partners',
  'Latin America direct sales through regional distributors',
].map((label, index) => ({
  id: `region-${index}`,
  value: { type: 'string' as const, value: label },
}));

const regionsPick = (picked: number) =>
  ({
    id: `event-regions-${picked}`,
    actorId: 'user-a',
    entityId: 'contact-kept',
    entityType: person,
    occurredAt: new Date(Date.now() - 40_000 + picked * 1_000).toISOString(),
    action: {
      kind: 'property-changed',
      property: 'regions',
      from: undefined,
      to: {
        type: 'SelectOption',
        value: REGIONS.slice(0, picked).map((region) => region.id),
      },
    },
  }) satisfies ActivityEvent;

const TAGS = ['Bug', 'Urgent'].map((label) => ({
  id: `tag-${label.toLowerCase()}`,
  value: { type: 'string' as const, value: label },
}));

const tagAdded = {
  id: 'event-tags',
  actorId: 'user-a',
  entityId: 'contact-kept',
  entityType: person,
  occurredAt: new Date(Date.now() - 20_000).toISOString(),
  action: {
    kind: 'property-changed',
    property: 'tags',
    from: { type: 'SelectOption', value: ['tag-bug'] },
    to: { type: 'SelectOption', value: ['tag-bug', 'tag-urgent'] },
  },
} satisfies ActivityEvent;

const STAGES = ['Negotiation underway', 'Closed won'].map((label, index) => ({
  id: `stage-${index}`,
  value: { type: 'string' as const, value: label },
}));

const stagePick = (stage: number, ago: number) =>
  ({
    id: `event-stage-${stage}`,
    actorId: 'user-a',
    entityId: 'contact-kept',
    entityType: person,
    occurredAt: new Date(Date.now() - ago).toISOString(),
    action: {
      kind: 'property-changed',
      property: 'renewal-stage',
      from: undefined,
      to: { type: 'SelectOption', value: [`stage-${stage}`] },
    },
  }) satisfies ActivityEvent;

const OPTIONS: Record<string, typeof REGIONS> = {
  regions: REGIONS,
  tags: TAGS,
  'renewal-stage': STAGES,
};

const NAMES: Record<string, string> = {
  stage: 'Stage',
  'expected-points': 'Expected Story Points',
  regions: 'Regions covered',
  'renewal-stage': 'Expected renewal stage this quarter',
  tags: 'Tags',
};

const RECORD_NAMES: Partial<Record<ActivityDisplayEntityType, string>> = {
  CONTACT: 'Sam Rivera',
  COMPANY: 'Acme',
};

const SHORT_NAMED = 'contact-short';

const context: ActivityContext = {
  graphql: () => ({}) as Client,
  currentUserId: () => 'user-a',
  displayName: () => () => undefined,
  botName: () => () => undefined,
  entityTypeShown: () => true,
  entityDisplay: (entityId, entityType) => ({
    name: () =>
      entityId() === SHORT_NAMED
        ? 'Li'
        : (RECORD_NAMES[entityType()] ?? 'Unknown'),
    icon: () => (
      <EntityIcon
        targetType={entityType() === 'COMPANY' ? 'crm_company' : 'contact'}
        size="xs"
      />
    ),
    isLoading: () => false,
    blockOrFileType: () => null,
    linkParams: () => undefined,
  }),
  propertyDefinition: (property) => () =>
    ({
      displayName: NAMES[property() ?? ''],
      options: OPTIONS[property() ?? ''],
    }) as PropertyDefinitionDomain,
};

const multiSelectChanges = [
  tagAdded,
  regionsPick(4),
  regionsPick(3),
  regionsPick(2),
  regionsPick(1),
];

const screenEntries = () =>
  collapseRuns([
    ...multiSelectChanges,
    stagePick(0, 60_000),
    stagePick(1, 61_000),
    pointsChange('event-points-2', 3, 120_000),
    pointsChange('event-points-1', 2, 180_000),
    companyMerge,
    pointsChange('event-deleted-2', 5, 300_000, 'deleted-property'),
    pointsChange('event-deleted-1', 4, 360_000, 'deleted-property'),
  ]);

function ScreenFeed(props: { label: string; class: string }) {
  const [feed, setFeed] = createSignal<HTMLElement>();
  const valuesBelow = createValuesBelow(feed);
  return (
    <section
      ref={setFeed}
      aria-label={props.label}
      class={`border-edge-muted border-y py-2 ${props.class}`}
    >
      <ActivityContextProvider value={context}>
        <For each={screenEntries()}>
          {(entry) => (
            <ActivityTimelineRow
              entry={entry}
              actorName="You"
              valuesBelow={valuesBelow()}
            />
          )}
        </For>
      </ActivityContextProvider>
    </section>
  );
}

render(
  () => (
    <main class="flex min-h-dvh flex-col gap-4 bg-panel py-4 text-ink">
      <section
        aria-label="Activity"
        class="mx-4 max-w-80 rounded-lg border border-edge-muted p-2"
      >
        <ActivityContextProvider value={context}>
          <ReadyActivityList
            events={[
              ...multiSelectChanges,
              merge,
              pointsChange('event-points-2', 3, 120_000),
              pointsChange('event-points-1', 2, 180_000),
            ]}
          />
        </ActivityContextProvider>
      </section>
      <ScreenFeed label="Activity screen" class="w-full max-w-3xl" />
      <ScreenFeed
        label="Activity screen in a narrow split"
        class="w-full max-w-[400px]"
      />
      <section
        aria-label="Activity screen for a short name"
        class="w-full max-w-[400px] border-edge-muted border-y py-2"
      >
        <ActivityContextProvider value={context}>
          <ActivityTimelineRow
            entry={
              collapseRuns([
                pointsChange(
                  'event-short',
                  6,
                  30_000,
                  'expected-points',
                  SHORT_NAMED
                ),
              ])[0]
            }
            actorName="You"
          />
        </ActivityContextProvider>
      </section>
      <section
        aria-label="Activity card"
        class="mx-4 max-w-[340px] rounded-lg border border-edge-muted py-2"
      >
        <ActivityContextProvider value={context}>
          <For each={collapseRuns(multiSelectChanges)}>
            {(entry) => <ActivityTimelineRow entry={entry} showActor={false} />}
          </For>
        </ActivityContextProvider>
      </section>
    </main>
  ),
  document.getElementById('root')!
);
