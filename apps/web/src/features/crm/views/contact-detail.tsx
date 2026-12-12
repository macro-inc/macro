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
import { CrmAccessFallback } from '../components/access-denied';
import { CrmListSkeleton } from '../components/list-state';
import { RecordDetailError } from '../components/record-error';
import { RecordLayout } from '../components/record-layout';
import { RecordOverview } from '../components/record-overview';
import { useCrmContext } from '../context/crm-context';
import { contactEmails } from '../core/contact';
import {
  type ContactSection,
  type CrmRecordScope,
  RECORD_PANEL_ORDER,
  sameRecordScope,
} from '../core/record';
import { ContactDiscussionSection } from './contact-discussion-section';
import { ContactEmailsSection } from './contact-emails-section';
import { ContactHeader } from './contact-header';
import { ContactRecentEmails } from './recent-emails';
import {
  RecordCallsSection,
  RecordFilesSection,
  RecordReferencesSection,
} from './record-associations';
import { RecordDetailsSection } from './record-details-section';
import { createRecordRead, refreshRecordWhenShown } from './record-refresh';
import { useContactQuery, useCrmPermissions } from './use-crm';

/**
 * Root of the contact detail view, laid out like a project: the host's top
 * bar picks the section, Overview shows the contact and its discussion, and
 * the other sections list its emails, files, tasks, projects and calls.
 * Properties and references stay in the floating information panel.
 */
type ContactProps = {
  contactId: string;
  section?: ContactSection;
  headerToggle?: boolean;
  onBack?: () => void;
  backLabel?: string;
  onOpenCompany?: (companyId: string) => boolean;
  onOpenPipeline?: (pipelineId: string) => void;
  onShowEmails?: () => void;
  /** Shows the contact `contactId` was merged into, under its own id. */
  onMerged?: (survivorId: string) => void;
};

export function Contact(props: ContactProps) {
  const context = useCrmContext();
  return (
    <TraceFlow
      name="crm.contact"
      key={() => `${props.contactId}:${props.section ?? 'overview'}`}
      attributes={{
        'contact.id': props.contactId,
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
        <ContactContent {...props} />
      </Show>
    </TraceFlow>
  );
}

function ContactContent(props: ContactProps) {
  const context = useCrmContext();
  const { canEditCrm } = useCrmPermissions();
  const contactQuery = useContactQuery(() => props.contactId);
  usePending('crm.record', () => contactQuery.isLoading);
  refreshRecordWhenShown(contactQuery);
  const readRecord = createRecordRead(contactQuery);
  const contact = () => contactQuery.data;
  // Its sections read by the shown id, which a merged contact no longer has.
  createEffect(() => {
    const current = contactQuery.isSuccess ? contactQuery.data : undefined;
    if (current && current.id.toLowerCase() !== props.contactId.toLowerCase())
      untrack(() => props.onMerged?.(current.id));
  });
  // A merged contact's open is recorded by the page it moves to.
  createOpenTracker(
    'contact',
    () => {
      const id = contact()?.id;
      return id?.toLowerCase() === props.contactId.toLowerCase()
        ? id
        : undefined;
    },
    { ownBlock: true }
  );
  onCleanup(
    context.registerTaskComposerRecord(() => ({
      type: 'contact',
      id: props.contactId,
      companyId: contact()?.companyId,
    }))
  );
  const section = () => props.section ?? 'overview';
  const scope = createMemo(
    (): CrmRecordScope | undefined => {
      const current = contact();
      if (!current) return;
      return {
        type: 'contact',
        id: current.id,
        emails: contactEmails(current),
        companyId: current.companyId,
      };
    },
    undefined,
    { equals: sameRecordScope }
  );

  const renderError = (onRetry: () => void) => (
    <RecordDetailError
      record="contact"
      onRetry={onRetry}
      onBack={props.onBack}
      backLabel={props.backLabel}
    />
  );

  return (
    <ErrorBoundary
      fallback={(cause, reset) => {
        console.error('Failed to render CRM contact', cause);
        return renderError(reset);
      }}
    >
      <Show
        when={!(contactQuery.isError && !contact())}
        fallback={renderError(readRecord)}
      >
        <RecordLayout headerToggle={props.headerToggle}>
          <div class="flex size-full min-h-0 min-w-0 flex-col">
            <div class="min-h-0 min-w-0 flex-1">
              <Switch>
                <Match when={section() === 'overview'}>
                  <RecordOverview>
                    <ContactHeader
                      contact={contact()}
                      onOpenCompany={props.onOpenCompany}
                    />
                    <context.PipelineEntries
                      record={{ type: 'contact', id: props.contactId }}
                      onOpenPipeline={props.onOpenPipeline}
                    />
                    <ContactRecentEmails
                      contact={contact()}
                      onViewAll={props.onShowEmails}
                      onFailure={readRecord}
                    />
                    <ContactDiscussionSection
                      contactId={props.contactId}
                      headerReady={!contactQuery.isPending}
                    />
                  </RecordOverview>
                </Match>
                <Match when={section() === 'emails'}>
                  <ContactEmailsSection
                    contact={contact()}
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

          <RecordDetailsSection
            contact={contact()}
            onOpenCompany={props.onOpenCompany}
          />
          <SidePanel.Section
            id="contact-properties"
            title="Properties"
            order={RECORD_PANEL_ORDER.properties}
            defaultOpen
            render={(renderSection) => (
              <EntityPropertiesSection
                entityId={props.contactId}
                entityType="CONTACT"
                canEdit={canEditCrm()}
                renderSection={renderSection}
              />
            )}
          />
          <Suspense fallback={null}>
            <context.RecordActivity
              record={{ type: 'contact', id: props.contactId }}
              order={RECORD_PANEL_ORDER.activity}
            />
          </Suspense>
          <SidePanel.Section
            id="contact-references"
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
