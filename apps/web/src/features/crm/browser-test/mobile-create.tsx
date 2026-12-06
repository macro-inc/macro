import '@app/index.css';
import { CollectionPanes, ViewShell } from '@app/components/view-shell';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { t } from '@app/lib/i18n';
import { activeElement, mountGlobalFocusListener } from '@app/signal/focus';
import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { FloatRegionHost } from '@components/app/mobile/float-regions/FloatRegionHost';
import { MobileCreateButton } from '@components/app/mobile/MobileCreateButton';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import { isEditableInput } from '@core/util/isEditableInput';
import { createSignal, Match, Show, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import {
  CRM_DETAIL_FALLBACK_FLOAT_PRIORITY,
  CRM_SETTINGS_FLOAT_PRIORITY,
  CRM_SUBVIEW_FLOAT_PRIORITY,
  CrmMobileCreatePill,
  CrmWorkspaceMobileCreatePill,
} from '../components/crm-mobile-create-pill';
import { CrmMobileTabs } from '../components/crm-mobile-tabs';
import { RecordSection } from '../components/record-section';
import {
  type CrmWorkspace,
  CrmWorkspaceProvider,
} from '../context/workspace-context';
import {
  type CrmAccessState,
  crmWorkspaceMobileCreate,
} from '../core/mobile-create';
import {
  type CrmActivityTab,
  isCrmActivityTab,
  pipelineIdOfTab,
} from '../core/navigation';
import type { PipelineRecordType } from '../core/pipeline';
import { PipelineAddEntry } from '../pipeline-add-entry';
import { ActivitySection } from '../views/activity-section';

type FixturePipeline = {
  id: string;
  name: string;
  recordType: PipelineRecordType | null;
  canEdit: boolean;
};

type DetailMode = 'none' | 'overview' | 'section' | 'settings';

const PIPELINES: FixturePipeline[] = [
  { id: 'co-deals', name: 'Deals', recordType: 'company', canEdit: true },
  { id: 'hiring', name: 'Hiring', recordType: 'contact', canEdit: true },
  { id: 'custom-edit', name: 'Custom', recordType: null, canEdit: true },
  { id: 'custom-ro', name: 'Custom RO', recordType: null, canEdit: false },
];

const ACTIVITY_PROPS: Record<
  Exclude<CrmActivityTab, 'tasks'>,
  {
    label: string;
    searchLabel: string;
    createLabel: string;
    mobileCreateLabel: () => string;
    mobileCreateAriaLabel: () => string;
  }
> = {
  email: {
    label: 'Sales Email',
    searchLabel: 'Search Sales Email',
    createLabel: 'New email',
    mobileCreateLabel: () => t('create.emailLabel'),
    mobileCreateAriaLabel: () => t('mobile.newEmail'),
  },
  notes: {
    label: 'Sales Notes',
    searchLabel: 'Search Sales Notes',
    createLabel: 'New note',
    mobileCreateLabel: () => t('create.noteLabel'),
    mobileCreateAriaLabel: () => t('mobile.newNote'),
  },
  calls: {
    label: 'Sales Calls',
    searchLabel: 'Search Sales Calls',
    createLabel: 'New call',
    mobileCreateLabel: () => t('mobile.call'),
    mobileCreateAriaLabel: () => t('mobile.newCall'),
  },
};

function Fixture() {
  mountGlobalFocusListener();
  const [tab, setTab] = createSignal('active');
  const [accessState, setAccessState] = createSignal<CrmAccessState>('allowed');
  const [detailMode, setDetailMode] = createSignal<DetailMode>('none');
  const [activitySearch, setActivitySearch] = createSignal('');
  const [triggered, setTriggered] = createSignal<string[]>([]);

  const record = (name: string) => setTriggered((prev) => [...prev, name]);
  const pipelineId = () => pipelineIdOfTab(tab());
  const pipeline = () => PIPELINES.find((item) => item.id === pipelineId());
  const genericPipeline = () => {
    const current = pipeline();
    return current && current.recordType === null ? current : undefined;
  };
  const activityTab = () => {
    const current = tab();
    return isCrmActivityTab(current) ? current : undefined;
  };
  const nonTaskActivityTab = () => {
    const current = activityTab();
    return current && current !== 'tasks' ? current : undefined;
  };
  // Matches `crmAccessAllowed()` (true on allowed/pending/error, false only on denied).
  const crmAllowedOptimistic = () => accessState() !== 'denied';
  const mode = () =>
    crmWorkspaceMobileCreate({
      accessState: accessState(),
      peopleActive: tab() === 'people',
      activityTab: activityTab(),
      pipelineId: pipelineId(),
      pipelineRecordType: pipeline()?.recordType,
    });

  const workspaceStub = {
    host: {
      scopeId: 'mobile-create-fixture',
      isActive: () => true,
      focus: () => {},
    },
  } as unknown as CrmWorkspace;

  return (
    <CrmWorkspaceProvider value={workspaceStub}>
      <main class="relative flex h-dvh flex-col bg-panel text-ink">
        <div class="flex flex-wrap items-center gap-2 border-b border-edge p-2">
          <button
            type="button"
            onClick={() => setAccessState('allowed')}
            aria-pressed={accessState() === 'allowed'}
          >
            Access allowed
          </button>
          <button
            type="button"
            onClick={() => setAccessState('pending')}
            aria-pressed={accessState() === 'pending'}
          >
            Access pending
          </button>
          <button
            type="button"
            onClick={() => setAccessState('error')}
            aria-pressed={accessState() === 'error'}
          >
            Access error
          </button>
          <button
            type="button"
            onClick={() => setAccessState('denied')}
            aria-pressed={accessState() === 'denied'}
          >
            Access denied
          </button>
          <button type="button" onClick={() => setDetailMode('none')}>
            Detail none
          </button>
          <button type="button" onClick={() => setDetailMode('overview')}>
            Detail overview
          </button>
          <button type="button" onClick={() => setDetailMode('section')}>
            Detail section
          </button>
          <button type="button" onClick={() => setDetailMode('settings')}>
            Detail settings
          </button>
          <input aria-label="Search input" type="search" />
        </div>

        {/* Production app-wide MobilePageActionRow fallback at priority -1. */}
        <FloatRegion
          region="accessory"
          priority={-1}
          active={() =>
            !virtualKeyboardVisible() && !isEditableInput(activeElement())
          }
        >
          <div class="flex justify-end px-(--mobile-chrome-gutter)">
            <MobileCreateButton
              label={
                crmAllowedOptimistic() ? t('mobile.company') : t('mobile.new')
              }
              ariaLabel={
                crmAllowedOptimistic()
                  ? t('mobile.newCompany')
                  : t('mobile.new')
              }
              onClick={() =>
                record(crmAllowedOptimistic() ? 'app-company' : 'app-new')
              }
            />
          </div>
        </FloatRegion>

        <div class="flex min-h-0 flex-1">
          <ViewShell.Root contentLayout="collection">
            <CollectionPanes
              hasDetail={detailMode() !== 'none'}
              returnToList={() => {
                setDetailMode('none');
              }}
              list={
                <div class="flex min-h-0 flex-1 flex-col">
                  <CrmMobileTabs
                    canAccess={crmAllowedOptimistic()}
                    active={tab()}
                    pipelines={PIPELINES.map((item) => ({
                      id: item.id,
                      name: item.name,
                    }))}
                    lists={[]}
                    onNavigate={setTab}
                  />

                  <CrmWorkspaceMobileCreatePill
                    mode={mode()}
                    onCreateCompany={() => record('company')}
                    onCreateContact={() => record('contact')}
                  />

                  <Show when={activityTab() === 'tasks'}>
                    <CrmMobileCreatePill
                      priority={CRM_SUBVIEW_FLOAT_PRIORITY}
                      action={{
                        label: t('create.taskLabel'),
                        ariaLabel: t('mobile.newTask'),
                        onClick: () => record('activity:tasks'),
                      }}
                    />
                  </Show>

                  <Show when={nonTaskActivityTab()} keyed>
                    {(current) => {
                      const meta = ACTIVITY_PROPS[current];
                      return (
                        <ActivitySection
                          label={meta.label}
                          searchLabel={meta.searchLabel}
                          search={activitySearch()}
                          onSearchChange={setActivitySearch}
                          createLabel={meta.createLabel}
                          mobileCreateLabel={meta.mobileCreateLabel()}
                          mobileCreateAriaLabel={meta.mobileCreateAriaLabel()}
                          onCreate={() => record(`activity:${current}`)}
                        >
                          <div class="p-4">{meta.label} rows</div>
                        </ActivitySection>
                      );
                    }}
                  </Show>

                  <Show when={genericPipeline()}>
                    {(current) => (
                      <div data-testid="pipeline-toolbar" class="p-2">
                        <PipelineAddEntry
                          canEdit={current().canEdit}
                          canAccess={crmAllowedOptimistic()}
                          onCreate={() => record(`entry:${current().id}`)}
                        />
                      </div>
                    )}
                  </Show>
                </div>
              }
            >
              <Show when={crmAllowedOptimistic()}>
                <CrmMobileCreatePill
                  priority={CRM_DETAIL_FALLBACK_FLOAT_PRIORITY}
                />
              </Show>
              <Switch>
                <Match when={detailMode() === 'overview'}>
                  <div class="p-4">Record overview</div>
                </Match>
                <Match when={detailMode() === 'settings'}>
                  <div class="p-4">CRM settings</div>
                  <Show when={crmAllowedOptimistic()}>
                    <CrmMobileCreatePill
                      priority={CRM_SETTINGS_FLOAT_PRIORITY}
                    />
                  </Show>
                </Match>
                <Match when={detailMode() === 'section'}>
                  <RecordSection
                    title="Team"
                    search=""
                    onSearchChange={() => {}}
                    createAction={{
                      label: 'Add contact',
                      onClick: () => record('record-section-contact'),
                    }}
                  >
                    <div>Team rows</div>
                  </RecordSection>
                </Match>
              </Switch>
            </CollectionPanes>
          </ViewShell.Root>
        </div>

        <FloatRegionHost />
        <output data-testid="triggered">{JSON.stringify(triggered())}</output>
      </main>
    </CrmWorkspaceProvider>
  );
}

document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme('Macro Light');
const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
render(() => <Fixture />, root);
