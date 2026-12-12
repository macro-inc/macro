import { EntityPropertiesSection } from '@app/features/property/side-panel/properties/EntityPropertiesSection';
import { TraceFlow, usePending } from '@app/observability/flow';
import { SidePanel } from '@components/app/side-panel';
import { createOpenTracker } from '@core/internal/open-tracker';
import {
  createEffect,
  createMemo,
  ErrorBoundary,
  Match,
  onCleanup,
  Show,
  Suspense,
  Switch,
  untrack,
} from 'solid-js';
import { CompanyDiscussionSection } from '../company-discussion-section';
import { CrmAccessFallback } from '../components/access-denied';
import { CrmListSkeleton } from '../components/list-state';
import { RecordDetailError } from '../components/record-error';
import { RecordLayout } from '../components/record-layout';
import { RecordOverview } from '../components/record-overview';
import { useCrmContext } from '../context/crm-context';
import type { CrmContact as CompanyContact } from '../core/contact';
import {
  type CompanySection,
  type CrmRecordScope,
  RECORD_PANEL_ORDER,
  sameRecordScope,
} from '../core/record';
import { CompanyContactsSection } from './company-contacts-section';
import { CompanyEmailsSection } from './company-emails-section';
import { CompanyHeader } from './company-header';
import { CompanyListsSection } from './company-list-membership';
import { CompanySharingSection } from './company-sharing-section';
import { CompanyRecentEmails } from './recent-emails';
import {
  RecordCallsSection,
  RecordFilesSection,
  RecordReferencesSection,
} from './record-associations';
import { RecordDetailsSection } from './record-details-section';
import { createRecordRead, refreshRecordWhenShown } from './record-refresh';
import { useCompanyQuery, useCrmPermissions } from './use-crm';

/**
 * Root of the company detail view, laid out like a project: the host's top
 * tab row picks the section, Overview shows the company with its description and
 * discussion, and the other sections list its team, emails, files, tasks,
 * projects and calls. Properties, sharing, and references open in the floating
 * information panel.
 */
type CompanyProps = {
  companyId: string;
  section?: CompanySection;
  headerToggle?: boolean;
  onBack?: () => void;
  backLabel?: string;
  onOpenContact?: (contact: CompanyContact) => void;
  onOpenPipeline?: (pipelineId: string) => void;
  onShowEmails?: () => void;
  /** Shows the company `companyId` was merged into, under its own id. */
  onMerged?: (survivorId: string) => void;
};

export function Company(props: CompanyProps) {
  const context = useCrmContext();
  return (
    <TraceFlow
      name="crm.company"
      key={() => `${props.companyId}:${props.section ?? 'overview'}`}
      attributes={{
        'company.id': props.companyId,
        'crm.section': props.section ?? 'overview',
      }}
    >
      <Show
        when={context.canAccess()}
        fallback={
          <CrmAccessFallback
            state={context.accessState()}
            onRetry={context.retryAccess}
            onRecheck={context.recheckAccess}
          />
        }
      >
        <CompanyContent {...props} />
      </Show>
    </TraceFlow>
  );
}

function CompanyContent(props: CompanyProps) {
  const context = useCrmContext();
  onCleanup(
    context.registerTaskComposerRecord(() => ({
      type: 'company',
      id: props.companyId,
    }))
  );
  const listsEnabled = context.listsEnabled();
  const { canEditCrm } = useCrmPermissions();
  const { company, query } = useCompanyQuery(() => props.companyId);
  usePending('crm.record', () => query.isLoading);
  refreshRecordWhenShown(query);
  const readRecord = createRecordRead(query);
  // Its sections read by the shown id, which a merged company no longer has.
  createEffect(() => {
    const current = company();
    if (current && current.id.toLowerCase() !== props.companyId.toLowerCase())
      untrack(() => props.onMerged?.(current.id));
  });
  // A merged company's open is recorded by the page it moves to.
  createOpenTracker(
    'company',
    () => {
      const id = company()?.id;
      return id?.toLowerCase() === props.companyId.toLowerCase()
        ? id
        : undefined;
    },
    { ownBlock: true }
  );
  const section = () => props.section ?? 'overview';
  const scope = createMemo(
    (): CrmRecordScope | undefined => {
      const current = company();
      if (!current) return;
      return {
        type: 'company',
        id: current.id,
        domains: current.domains.map((domain) => domain.domain),
      };
    },
    undefined,
    { equals: sameRecordScope }
  );

  const renderError = (onRetry: () => void) => (
    <RecordDetailError
      record="company"
      onRetry={onRetry}
      onBack={props.onBack}
      backLabel={props.backLabel}
    />
  );

  return (
    <ErrorBoundary
      fallback={(cause, reset) => {
        console.error('Failed to render CRM company', cause);
        return renderError(reset);
      }}
    >
      <Show
        when={!(query.isError && !company())}
        fallback={renderError(readRecord)}
      >
        <RecordLayout headerToggle={props.headerToggle}>
          <div class="flex size-full min-h-0 min-w-0 flex-col">
            <div class="min-h-0 min-w-0 flex-1">
              <Switch>
                <Match when={section() === 'overview'}>
                  <RecordOverview>
                    <CompanyHeader company={company()} />
                    <context.PipelineEntries
                      record={{ type: 'company', id: props.companyId }}
                      onOpenPipeline={props.onOpenPipeline}
                    />
                    <CompanyRecentEmails
                      company={company()}
                      onViewAll={props.onShowEmails}
                      onFailure={readRecord}
                    />
                    <CompanyDiscussionSection
                      companyId={props.companyId}
                      headerReady={!query.isPending}
                    />
                  </RecordOverview>
                </Match>
                <Match when={section() === 'team'}>
                  <CompanyContactsSection
                    company={company()}
                    onOpenContact={props.onOpenContact}
                    onFailure={readRecord}
                  />
                </Match>
                <Match when={section() === 'emails'}>
                  <CompanyEmailsSection
                    company={company()}
                    onFailure={readRecord}
                  />
                </Match>
                <Match when={section() === 'files'}>
                  <RecordFilesSection scope={scope()} onFailure={readRecord} />
                </Match>
                <Match when={section() === 'tasks'}>
                  <Suspense
                    fallback={<CrmListSkeleton label="Loading tasks" />}
                  >
                    <Show
                      when={scope()}
                      fallback={<CrmListSkeleton label="Loading tasks" />}
                    >
                      {(current) => (
                        <context.RecordTasks
                          scope={current()}
                          onFailure={readRecord}
                        />
                      )}
                    </Show>
                  </Suspense>
                </Match>
                <Match when={section() === 'projects'}>
                  <Suspense
                    fallback={<CrmListSkeleton label="Loading projects" />}
                  >
                    <Show
                      when={scope()}
                      fallback={<CrmListSkeleton label="Loading projects" />}
                    >
                      {(current) => (
                        <context.RecordProjects
                          scope={current()}
                          onFailure={readRecord}
                        />
                      )}
                    </Show>
                  </Suspense>
                </Match>
                <Match when={section() === 'calls'}>
                  <RecordCallsSection scope={scope()} onFailure={readRecord} />
                </Match>
              </Switch>
            </div>
          </div>

          <RecordDetailsSection company={company()} />
          <SidePanel.Section
            id="company-properties"
            title="Properties"
            order={RECORD_PANEL_ORDER.properties}
            defaultOpen
            render={(renderSection) => (
              <EntityPropertiesSection
                entityId={props.companyId}
                entityType="COMPANY"
                canEdit={canEditCrm()}
                renderSection={renderSection}
              />
            )}
          />
          <Show when={listsEnabled()}>
            <Suspense fallback={null}>
              <CompanyListsSection companyId={props.companyId} />
            </Suspense>
          </Show>
          <SidePanel.Section
            id="company-sharing"
            title="Email sharing"
            order={RECORD_PANEL_ORDER.sharing}
          >
            <CompanySharingSection company={company()} />
          </SidePanel.Section>
          <Suspense fallback={null}>
            <context.RecordActivity
              record={{ type: 'company', id: props.companyId }}
              order={RECORD_PANEL_ORDER.activity}
            />
          </Suspense>
          <SidePanel.Section
            id="company-references"
            title="References"
            order={RECORD_PANEL_ORDER.references}
          >
            <RecordReferencesSection scope={scope()} onFailure={readRecord} />
          </SidePanel.Section>
        </RecordLayout>
      </Show>
    </ErrorBoundary>
  );
}
