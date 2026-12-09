import { ViewBreadcrumbs } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { SidePanel } from '@components/app/side-panel';
import { CrmRecordIcon } from '@core/component/CrmRecordIcon';
import {
  createParamsState,
  ParamsProvider,
} from '@core/component/ParamsProvider';
import { COMMENT_LINK_PARAM } from '@core/messages/comment-link';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Tooltip } from '@ui';
import {
  createEffect,
  createMemo,
  ErrorBoundary,
  For,
  type JSX,
  on,
  onCleanup,
  onMount,
  Show,
  Suspense,
  untrack,
} from 'solid-js';
import { RecordDetailError } from '../components/record-error';
import { CrmRecordSkeleton } from '../components/record-skeleton';
import { RecordTabs } from '../components/record-tabs';
import { useCrmContext } from '../context/crm-context';
import type { CrmCommentTarget } from '../context/workspace-context';
import {
  COMPANY_SECTIONS,
  CONTACT_SECTIONS,
  type CompanySection,
  type ContactSection,
  type CrmMergeSurvivor,
  type CrmRecordRef,
  type CrmRecordSection,
} from '../core/record';
import { Company } from './company-detail';
import { Contact } from './contact-detail';
import { RecordHeaderActions } from './record-header-actions';
import { useRecordTabKeys } from './record-tab-keys';
import { useCompanyQuery, useContactQuery } from './use-crm';

const recordKey = (record: CrmRecordRef) => `${record.type}:${record.id}`;

export function createRecordName(record: CrmRecordRef): () => string {
  const fallback =
    record.name || (record.type === 'company' ? 'Company' : 'Contact');
  if (record.type === 'company') {
    const { company } = useCompanyQuery(() => record.id);
    return () => company()?.name ?? fallback;
  }
  const query = useContactQuery(() => record.id);
  return () => {
    const contact = query.data;
    return contact?.name ?? contact?.email ?? fallback;
  };
}

function sectionOf<T extends CrmRecordSection>(
  sections: readonly T[],
  section: CrmRecordSection | undefined
): T {
  return sections.find((candidate) => candidate === section) ?? sections[0]!;
}

/**
 * Records opened inside the CRM workspace. Each opened record appends a
 * breadcrumb after the originating view; reopening one already in the trail
 * returns to it.
 */
type CrmRecordDetailProps = {
  /** Opened records, oldest first; the last one is shown. */
  records: readonly CrmRecordRef[];
  section: CrmRecordSection | undefined;
  commentTarget?: CrmCommentTarget;
  viewName: string;
  onOpen: (records: readonly CrmRecordRef[]) => void;
  onSectionChange: (section: CrmRecordSection) => void;
  onClose: () => void;
  /** Shows the company or contact the shown one was merged into, in its place. */
  onMerged?: (survivor: CrmMergeSurvivor) => void;
  navigation: JSX.Element;
  onOpenPipeline?: (pipelineId: string) => void;
};

export function CrmRecordDetail(props: CrmRecordDetailProps) {
  const trail = () => props.records;
  // Each navigation brings new record objects; only another record remounts.
  const current = createMemo(() => trail()[trail().length - 1]!, undefined, {
    equals: (left, right) => recordKey(left) === recordKey(right),
  });
  // Keep the selected identity available even if the detail body shows an error.
  onCleanup(useCrmContext().registerTaskComposerRecord(current));
  const companySection = (): CompanySection =>
    sectionOf(COMPANY_SECTIONS, props.section);
  const contactSection = (): ContactSection =>
    sectionOf(CONTACT_SECTIONS, props.section);
  const recordTabsRef = useRecordTabKeys<CrmRecordSection>({
    sections: () =>
      current().type === 'contact' ? CONTACT_SECTIONS : COMPANY_SECTIONS,
    value: () =>
      current().type === 'contact' ? contactSection() : companySection(),
    onChange: (section) => props.onSectionChange(section),
  });
  const returnTo = (index: number) => {
    if (index === trail().length - 1) return;
    props.onOpen(trail().slice(0, index + 1));
  };
  const open = (record: CrmRecordRef) => {
    const index = trail().findIndex(
      (entry) => recordKey(entry) === recordKey(record)
    );
    if (index !== -1) return returnTo(index);
    props.onOpen([...trail(), record]);
  };
  const back = () =>
    trail().length > 1 ? returnTo(trail().length - 2) : props.onClose();
  let container: HTMLDivElement | undefined;
  const size = createElementSize(() => container);
  const compactTabs = () => !isTouchDevice() && (size.width ?? 0) < 900;
  onMount(() => container?.focus());

  return (
    <ViewBreadcrumbs.Root
      value={recordKey(current())}
      onChange={(value) => {
        if (value === 'crm-view') return props.onClose();
        const index = trail().findIndex(
          (record) => recordKey(record) === value
        );
        if (index !== -1) returnTo(index);
      }}
    >
      <ViewBreadcrumbs.Item
        value="crm-view"
        metadata={{ type: 'companies' }}
        order={0}
      >
        {(item) => (
          <Tooltip label={`Back to ${props.viewName}`} class="min-w-0">
            <ViewBreadcrumbs.Button
              isActive={item.isActive()}
              onClick={item.onSelect}
            >
              <span class="truncate">{props.viewName}</span>
            </ViewBreadcrumbs.Button>
          </Tooltip>
        )}
      </ViewBreadcrumbs.Item>
      <For each={trail().map(recordKey)}>
        {(key, index) => {
          const record = untrack(
            () => trail().find((entry) => recordKey(entry) === key)!
          );
          const name = createRecordName(record);
          return (
            <ViewBreadcrumbs.Item
              value={key}
              metadata={{ type: record.type, id: record.id }}
              order={index() + 1}
            >
              {(item) => (
                <Tooltip label={name()} class="min-w-0">
                  <ViewBreadcrumbs.Button
                    isActive={item.isActive()}
                    onClick={item.onSelect}
                    class="gap-1.5"
                  >
                    <CrmRecordIcon
                      recordId={record.id}
                      targetType={
                        record.type === 'company' ? 'crm_company' : 'contact'
                      }
                      size="xs"
                      class="shrink-0"
                    />
                    <span class="truncate">{name()}</span>
                  </ViewBreadcrumbs.Button>
                </Tooltip>
              )}
            </ViewBreadcrumbs.Item>
          );
        }}
      </For>
      <SidePanel.Root floating defaultOpen={false}>
        <div
          ref={container}
          tabindex={-1}
          data-pane-focus=""
          class="flex size-full min-h-0 min-w-0 flex-col overflow-hidden outline-none"
        >
          <div class="flex h-12 min-w-0 shrink-0 items-center gap-2 px-3 touch:gap-3 touch:border-b touch:border-edge-muted touch:px-4 touch:h-auto touch:min-h-12 touch:pt-[calc(var(--mobile-content-inset-top,var(--safe-top,0px))+0.5rem)] touch:pb-2 mobile:flex-wrap">
            {props.navigation}
            <ViewBreadcrumbs.Outlet
              aria-label="CRM record location"
              class="min-w-0 shrink mobile:flex-1"
            />
            <div class="min-w-0 not-touch:overflow-x-auto mobile:order-last mobile:flex mobile:basis-full">
              <Show
                when={current().type === 'contact'}
                fallback={
                  <RecordTabs
                    sections={COMPANY_SECTIONS}
                    compact={compactTabs()}
                    value={companySection()}
                    onChange={props.onSectionChange}
                    tabsRef={recordTabsRef}
                  />
                }
              >
                <RecordTabs
                  sections={CONTACT_SECTIONS}
                  compact={compactTabs()}
                  value={contactSection()}
                  onChange={props.onSectionChange}
                  tabsRef={recordTabsRef}
                />
              </Show>
            </div>
            <RecordHeaderActions record={current()} />
          </div>
          <div class="relative min-h-0 min-w-0 flex-1 touch:[--mobile-content-inset-top:0px]">
            <Show when={current()} keyed>
              {(record) => (
                <RecordContent
                  record={record}
                  nested={trail().length > 1}
                  commentTarget={props.commentTarget}
                  onBack={back}
                >
                  <Show
                    when={record.type === 'contact'}
                    fallback={
                      <Company
                        companyId={record.id}
                        section={companySection()}
                        headerToggle={false}
                        onBack={back}
                        backLabel={
                          trail().length > 1
                            ? t('crmRecord.goBack')
                            : t('crmRecord.backToView')
                        }
                        onOpenPipeline={props.onOpenPipeline}
                        onShowEmails={() => props.onSectionChange('emails')}
                        onMerged={(id) =>
                          props.onMerged?.({ type: 'company', id })
                        }
                        onOpenContact={(contact) =>
                          open({
                            type: 'contact',
                            id: contact.id,
                            name: contact.name ?? contact.email ?? '',
                          })
                        }
                      />
                    }
                  >
                    <Contact
                      contactId={record.id}
                      section={contactSection()}
                      headerToggle={false}
                      onBack={back}
                      backLabel={
                        trail().length > 1
                          ? t('crmRecord.goBack')
                          : t('crmRecord.backToView')
                      }
                      onOpenPipeline={props.onOpenPipeline}
                      onShowEmails={() => props.onSectionChange('emails')}
                      onMerged={(id) =>
                        props.onMerged?.({ type: 'contact', id })
                      }
                      onOpenCompany={(companyId) => {
                        open({ type: 'company', id: companyId, name: '' });
                        return true;
                      }}
                    />
                  </Show>
                </RecordContent>
              )}
            </Show>
          </div>
        </div>
      </SidePanel.Root>
    </ViewBreadcrumbs.Root>
  );
}

function RecordContent(props: {
  record: CrmRecordRef;
  nested: boolean;
  commentTarget: CrmCommentTarget | undefined;
  onBack: () => void;
  children: JSX.Element;
}) {
  const source =
    props.record.type === 'company'
      ? (() => {
          const company = useCompanyQuery(() => props.record.id);
          return {
            query: company.query,
            hasData: () => Boolean(company.company()),
          };
        })()
      : (() => {
          const contact = useContactQuery(() => props.record.id);
          return {
            query: contact,
            hasData: () => contact.data !== undefined,
          };
        })();
  // The Discussion reads its linked message from these params; each request,
  // a new `seek`, scrolls to it again.
  const params = createParamsState();
  createEffect(
    on(
      () =>
        props.commentTarget &&
        `${props.commentTarget.commentId}:${props.commentTarget.seek}`,
      () => {
        const target = untrack(() => props.commentTarget);
        // Without a target, a remounted Discussion must not show the last one.
        params.navigate(
          target ? { [COMMENT_LINK_PARAM]: target.commentId } : {}
        );
      }
    )
  );
  const error = (onRetry: () => void) => (
    <RecordDetailError
      record={props.record.type}
      onRetry={onRetry}
      onBack={props.onBack}
      backLabel={
        props.nested ? t('crmRecord.goBack') : t('crmRecord.backToView')
      }
    />
  );
  return (
    <ErrorBoundary
      fallback={(cause, reset) => {
        console.error('Failed to render CRM record', cause);
        return error(reset);
      }}
    >
      <Show
        when={!(source.query.isError && !source.hasData())}
        fallback={error(() => fireAndForget(source.query.refetch(), 'crm'))}
      >
        <Suspense
          fallback={
            <CrmRecordSkeleton label={`Loading ${props.record.type}`} />
          }
        >
          <ParamsProvider state={params}>{props.children}</ParamsProvider>
        </Suspense>
      </Show>
    </ErrorBoundary>
  );
}
