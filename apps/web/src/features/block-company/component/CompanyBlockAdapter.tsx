import {
  Company,
  CompanyRecordActions,
  type CompanySection,
  CompanyTabs,
  CompanyVisibilityButton,
} from '@app/features/crm/crm-company';
import { useOpenMergedRecord } from '@app/features/crm/crm-merged-record';
import {
  type CrmRecordBlockProps,
  createRecordSection,
  followRecordCommentLink,
  mergedRecordBlockContent,
  recordLocationOpener,
} from '@app/features/crm/crm-record-block';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { CollapsibleHeaderItem } from '@components/app/split-layout/components/CollapsibleItem';
import { HeaderIsland } from '@components/app/split-layout/components/HeaderIsland';
import {
  SplitHeaderLeft,
  SplitHeaderRight,
} from '@components/app/split-layout/components/SplitHeader';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { useBlockId } from '@core/block';
import {
  createParamsState,
  ParamsProvider,
  useResolvedParam,
} from '@core/component/ParamsProvider';
import { COMMENT_LINK_PARAM } from '@core/messages/comment-link';
import { createMethodRegistration } from '@core/orchestrator';
import { blockHandleSignal } from '@core/signal/load';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import { Show } from 'solid-js';

/**
 * Legacy adapter: bridges the block/split-layout system to the standalone
 * `companies` feature package. All block-specific glue lives here; the
 * `companies` package itself has zero block dependencies.
 */
export function CompanyBlockAdapter(props: CrmRecordBlockProps) {
  const companyId = useBlockId();
  const params = createParamsState();
  const shownComment = useResolvedParam(params, COMMENT_LINK_PARAM);
  const [section, setSection] = createRecordSection({
    type: 'company',
    id: companyId,
  });
  const panel = useSplitPanelOrThrow();
  const chooseSection = (next: CompanySection) => {
    setSection(next);
    // Opening a file swaps this block out without leaving its history
    // entry, which is when entry state is otherwise captured.
    panel.handle.captureEntryState();
  };
  const showMessage = followRecordCommentLink(
    params,
    props[COMMENT_LINK_PARAM],
    () => chooseSection('overview')
  );
  const openMerged = useOpenMergedRecord(
    (survivor) =>
      panel.handle.replace({
        next: mergedRecordBlockContent(survivor, {
          section: section(),
          commentId: shownComment(),
        }),
        mergeHistory: true,
      }),
    shownComment
  );
  createMethodRegistration(blockHandleSignal.get, {
    goToLocationFromParams: recordLocationOpener(params, showMessage),
  });
  return (
    <>
      <Show when={crmAccessAllowed()}>
        <SplitHeaderLeft>
          <CollapsibleHeaderItem
            id="company-tabs"
            priority={1}
            containerClass="ph-no-capture min-w-0 h-full mx-2 touch:mx-0"
          >
            {(isCollapsed) => (
              <div
                class={
                  isCollapsed()
                    ? 'min-w-0 not-touch:overflow-x-auto not-touch:scrollbar-hidden'
                    : 'shrink-0'
                }
              >
                <CompanyTabs
                  value={section()}
                  onChange={chooseSection}
                  compact={isCollapsed()}
                />
              </div>
            )}
          </CollapsibleHeaderItem>
        </SplitHeaderLeft>
        <SplitHeaderRight>
          <HeaderIsland class="flex items-center gap-2 p-0">
            <CompanyRecordActions companyId={companyId} />
          </HeaderIsland>
          <HeaderIsland class="p-0">
            <HeaderActionGroup label="Company actions">
              <CompanyVisibilityButton grouped companyId={companyId} />
            </HeaderActionGroup>
          </HeaderIsland>
        </SplitHeaderRight>
      </Show>
      <ParamsProvider state={params}>
        <Company
          companyId={companyId}
          section={section()}
          onShowEmails={() => setSection('emails')}
          onMerged={(id) => openMerged({ type: 'company', id })}
        />
      </ParamsProvider>
    </>
  );
}
