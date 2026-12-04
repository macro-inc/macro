import '@app/index.css';
import type { PropertyDefinitionDomain } from '@property/types';
import type { Client } from '@urql/core';
import { render } from 'solid-js/web';
import {
  type ActivityContext,
  ActivityContextProvider,
} from '../../activity/context/activity-context';
import type { ActivityEvent } from '../../activity/core/event';
import { ReadyActivityList } from '../../activity/views/entity-activity-section';
import { applyTheme } from '../../theme/utils/themeUtils';

// A person's Activity as their details panel shows it, at the panel's width:
// a merge of a namesake, whose line and dropped value name the address that
// tells them apart, and two changes to a property with a long name.
applyTheme('Macro Light');
document.documentElement.dataset.touchDevice = String(
  matchMedia('(pointer: coarse)').matches
);

const merge: ActivityEvent = {
  id: 'event-merge',
  actorId: 'user-a',
  entityId: 'contact-kept',
  entityType: 'user',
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

const pointsChange = (id: string, value: number, ago: number) =>
  ({
    id,
    actorId: 'user-a',
    entityId: 'contact-kept',
    entityType: 'user',
    occurredAt: new Date(Date.now() - ago).toISOString(),
    action: {
      kind: 'property-changed',
      property: 'expected-points',
      from: undefined,
      to: { type: 'Number', value },
    },
  }) satisfies ActivityEvent;

const NAMES: Record<string, string> = {
  stage: 'Stage',
  'expected-points': 'Expected Story Points',
};

const context: ActivityContext = {
  graphql: () => ({}) as Client,
  currentUserId: () => 'user-a',
  displayName: () => () => undefined,
  botName: () => () => undefined,
  entityTypeShown: () => true,
  entityDisplay: () => ({
    name: () => '',
    icon: () => null,
    isLoading: () => false,
    blockOrFileType: () => null,
    linkParams: () => undefined,
  }),
  propertyDefinition: (property) => () =>
    ({ displayName: NAMES[property() ?? ''] }) as PropertyDefinitionDomain,
};

render(
  () => (
    <main class="min-h-dvh bg-panel p-4 text-ink">
      <section
        aria-label="Activity"
        class="w-full max-w-80 rounded-lg border border-edge-muted p-2"
      >
        <ActivityContextProvider value={context}>
          <ReadyActivityList
            events={[
              merge,
              pointsChange('event-points-2', 3, 120_000),
              pointsChange('event-points-1', 2, 180_000),
            ]}
          />
        </ActivityContextProvider>
      </section>
    </main>
  ),
  document.getElementById('root')!
);
