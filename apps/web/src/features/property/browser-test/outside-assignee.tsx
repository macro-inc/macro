import '@app/index.css';
import { createNotificationSource } from '@app/features/notifications/notification-source';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import { HoverCard } from '@core/component/HoverCard';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type {
  QuickAccessContextValue,
  QuickAccessList,
} from '@core/context/quickAccess/types';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createBlockOrchestrator } from '@core/orchestrator';
import { useListKeyBindings } from '@core/util/useListKeyBindings';
import { Property } from '@property';
import { authKeys } from '@queries/auth/keys';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { ImperativeDialogHost } from '@ui';
import { createSignal, type ParentProps } from 'solid-js';
import { render } from 'solid-js/web';
import { TaskBoardProperty } from '../../tasks-view/components/task-board-property';
import { ListPropertyValue } from '../component/ListPropertyValue';
import { SYSTEM_PROPERTY_IDS } from '../constants';
import { PropertiesProvider } from '../context/PropertiesContext';
import { EntityPropertyEditor } from '../editor/entity-property-editor';
import type { EntityProperty, PropertyApiValues } from '../types';

const VIEWER = 'macro|ada@example.com';
const TASK_ID = '0198a1b2-c3d4-7e5f-8061-728394a5b6c7';

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER,
  email: 'ada@example.com',
  authenticated: true,
});

const ASSIGNEES: EntityProperty = {
  propertyId: 'assignees-property',
  propertyDefinitionId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
  displayName: 'Assignees',
  isMultiSelect: true,
  specificEntityType: 'USER',
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'ENTITY',
  value: [{ entity_id: VIEWER, entity_type: 'USER' }],
};

const NOTHING_LISTED: QuickAccessList<never> = {
  items: () => [],
  totalCount: () => 0,
  hasMore: () => false,
  isLoading: () => false,
  isLoadingMore: () => false,
  error: () => undefined,
  loadMore: async () => {},
};

/** Nobody the viewer knows matches what the picker searches for. */
const QUICK_ACCESS: QuickAccessContextValue = {
  useList: () => NOTHING_LISTED,
  usesRecordSelection: () => false,
  usesSearchProjection: () => true,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  interactionForUser: () => undefined,
};

function AssigneesPill(props: { label: string }) {
  return (
    <Property.Root property={ASSIGNEES} canEdit onSave={async () => {}}>
      <Property.Pill>{props.label}</Property.Pill>
      <Property.PopoverEditor
        entitySelfFilter={{ entityType: 'TASK', blockId: TASK_ID }}
      />
    </Property.Root>
  );
}

/**
 * The bulk property editor over one task, searched and steered from its own
 * field as the property modal does, with the assignees it last saved written
 * out.
 */
function BulkEditor(props: { name: string; property: EntityProperty }) {
  const [section, setSection] = createSignal<HTMLElement>();
  const keybindings = useListKeyBindings(section);
  const [search, setSearch] = createSignal('');
  const [selectedIndex, setSelectedIndex] = createSignal(0);
  const [, setPlaceholder] = createSignal('');
  const [saved, setSaved] = createSignal<string[]>();
  const save = (values: PropertyApiValues) => {
    if (values.valueType !== 'ENTITY') return;
    setSaved((values.refs ?? []).map((reference) => reference.entity_id));
  };
  return (
    <section ref={setSection} aria-label={props.name} class="w-80 border">
      <input
        aria-label="Search assignees"
        value={search()}
        onInput={(event) => setSearch(event.currentTarget.value)}
      />
      <EntityPropertyEditor
        property={props.property}
        searchValue={search}
        selectedIndex={selectedIndex}
        setSelectedIndex={setSelectedIndex}
        onSubmit={() => {}}
        onSave={save}
        setKeybindings={keybindings}
        setPlaceholder={setPlaceholder}
        selectedEntityCount={1}
        savedValueState="known"
      />
      <p data-testid="saved-assignees">
        {saved()?.join(', ') ?? 'Nothing saved'}
      </p>
    </section>
  );
}

/** The app's state Share's send-to-channel reads; no notifications load. */
function AppState(props: ParentProps) {
  return (
    <GlobalAppStateProvider
      notificationSource={createNotificationSource(undefined, () => false)}
      blockOrchestrator={createBlockOrchestrator()}
    >
      {props.children}
    </GlobalAppStateProvider>
  );
}

function ProjectFilterFixture() {
  const [filtered, setFiltered] = createSignal('');
  const [empty, setEmpty] = createSignal(false);
  const project = (): EntityProperty => ({
    ...ASSIGNEES,
    propertyId: 'project-property',
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.PROJECT,
    displayName: 'Project',
    specificEntityType: 'INITIATIVE',
    value: empty()
      ? []
      : [
          {
            entity_id: '0198a1b2-c3d4-7e5f-8061-728394a5b6d1',
            entity_type: 'INITIATIVE',
          },
          {
            entity_id: '0198a1b2-c3d4-7e5f-8061-728394a5b6d2',
            entity_type: 'INITIATIVE',
          },
        ],
  });
  return (
    <PropertiesProvider
      entityType="TASK"
      canEdit={false}
      properties={() => [project()]}
      onRefresh={() => {}}
      onPropertyAdded={() => {}}
      onPropertyDeleted={() => {}}
      saveHandler={{ saveProperty: async () => {}, saveDate: async () => {} }}
    >
      <section aria-label="List project" class="w-60">
        <ListPropertyValue
          property={project()}
          entityId={TASK_ID}
          onFilterByEntity={setFiltered}
        />
      </section>
      <section aria-label="List assignee" class="w-60">
        <ListPropertyValue
          property={ASSIGNEES}
          entityId={TASK_ID}
          onFilterByEntity={setFiltered}
        />
      </section>
      <section aria-label="Board project">
        <TaskBoardProperty
          property={project()}
          taskId={TASK_ID}
          canEdit={false}
          onSave={async () => {}}
          onFilterByEntity={setFiltered}
        />
      </section>
      <section aria-label="Project without filter host" class="w-60">
        <ListPropertyValue property={project()} entityId={TASK_ID} />
      </section>
      <button type="button" onClick={() => setEmpty(true)}>
        Clear fixture projects
      </button>
      <output data-testid="filtered-project">{filtered()}</output>
    </PropertiesProvider>
  );
}

function Fixture() {
  if (new URLSearchParams(location.search).has('project-filter')) {
    return (
      <main class="flex flex-col items-start gap-8 p-8">
        <ProjectFilterFixture />
      </main>
    );
  }
  return (
    <>
      <main class="flex flex-col items-start gap-8 p-8">
        <AssigneesPill label="Assignees" />
        <button type="button">After</button>
        <HoverCard
          trigger={<span>Task preview</span>}
          content={
            <div class="p-4">
              <AssigneesPill label="Card assignees" />
            </div>
          }
        />
        <BulkEditor name="Assigned task" property={ASSIGNEES} />
        <BulkEditor
          name="Unassigned task"
          property={{ ...ASSIGNEES, value: [] }}
        />
      </main>
      <ImperativeDialogHost />
      <ToastRegion />
    </>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme('Macro Light');
render(
  () => (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <UserContextProvider>
            <ChannelDirectoryProvider
              directory={staticChannelDirectory(() => [])}
            >
              <QuickAccessContextProvider value={QUICK_ACCESS}>
                <EmailLinksContextProvider>
                  <AppState>
                    <MemoryRouter>
                      <Route path="*" component={Fixture} />
                    </MemoryRouter>
                  </AppState>
                </EmailLinksContextProvider>
              </QuickAccessContextProvider>
            </ChannelDirectoryProvider>
          </UserContextProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  ),
  root
);
