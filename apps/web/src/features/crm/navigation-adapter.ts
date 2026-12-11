import { useOptionalSplitRouter } from '@app/lib/split-router/solid/context';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useSplitLayout } from '@components/app/split-layout/layout';
import type {
  OpenWithSplitOptions,
  SplitContent,
  SplitHandle,
  SplitId,
} from '@components/app/split-layout/layoutManager';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import {
  canOpenInNewTab,
  openInNewTab,
} from '@components/app/tab-layout/open-in-new-tab';
import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { buildSimpleEntityUrl } from '@core/util/url';
import { getWebOrigin } from '@core/util/webOrigin';
import { openEntityInSplitFromUnifiedList } from '../next-soup/utils';
import type { CrmContext } from './context/crm-context';
import type { CrmViewConfig } from './core/saved-view';
import {
  crmPipelineContent,
  crmRecordYieldContent,
} from './crm-hosted-content';
import { leaveDeletedRecords } from './leave-deleted-records';
import {
  CRM_VIEW_URL_PARAM,
  encodeCrmViewParam,
} from './queries/saved-view-codec';
/** Share link for a CRM view, including its selected pipeline. */
export function buildCrmViewShareUrl(config: CrmViewConfig): string {
  const url = new URL('/app/companies', getWebOrigin());
  url.searchParams.set(CRM_VIEW_URL_PARAM, encodeCrmViewParam(config));
  return url.toString();
}

// CRM copy controls (record headers, the pipeline Share copy button, saved
// view rows and menus, company domain rows) confirm a copy in place, so these
// report failures only.
export async function copyCrmViewLink(config: CrmViewConfig) {
  return copyCrmLink(buildCrmViewShareUrl(config));
}
/** A pipeline's link opens Customers on it. */
export async function copyCrmPipelineLink(pipelineId: string) {
  return copyCrmLink(
    new URL(
      `/app/companies/pipeline/${encodeURIComponent(pipelineId)}`,
      getWebOrigin()
    ).toString()
  );
}
export async function copyCrmLink(url: string) {
  try {
    await navigator.clipboard.writeText(url);
    return true;
  } catch {
    toast.failure('Failed to copy link');
    return false;
  }
}
export async function copyCrmRecordLink(target: {
  type: 'company' | 'contact';
  id: string;
}) {
  try {
    await navigator.clipboard.writeText(buildSimpleEntityUrl(target));
    return true;
  } catch {
    toast.failure('Could not copy link. Please try again.');
    return false;
  }
}

export type CrmSplitTarget = {
  type: 'company' | 'contact' | 'email';
  id: string;
};

export type CrmSplitOpenOptions = {
  activate?: boolean;
  preferNewSplit?: boolean;
};

/**
 * Opens a CRM record or email in a split. On desktop, when another split
 * already shows the target (including inside Customers or a pipeline), brings
 * that split up and gives it keyboard focus without opening a duplicate.
 */
export function openCrmRecordWithSplit(
  layout: Pick<ReturnType<typeof useSplitLayout>, 'openWithSplit'>,
  target: CrmSplitTarget,
  options: CrmSplitOpenOptions | undefined,
  splits:
    | {
        paneShowing(
          content: SplitContent,
          exclude?: SplitId
        ): Pick<SplitHandle, 'id'> | undefined;
        activeSplit(): Pick<SplitHandle, 'id'> | undefined;
      }
    | undefined,
  splitHandle?: Pick<SplitHandle, 'id' | 'activate'>,
  touch = isTouchDevice()
): void {
  const openedFrom = splitHandle ?? splits?.activeSplit();
  const yieldsToShown =
    !touch && splits?.paneShowing(target, openedFrom?.id) !== undefined;
  if (!yieldsToShown) {
    layout.openWithSplit(target, options);
    return;
  }
  if (options?.activate !== false) {
    // Activate before navigating so the router's activation of the split
    // already showing the target is final.
    splitHandle?.activate();
  }
  const destination: SplitContent =
    target.type === 'company' || target.type === 'contact'
      ? crmRecordYieldContent({ type: target.type, id: target.id })
      : target;
  const openOptions: OpenWithSplitOptions = {
    ...options,
    preferNewSplit: false,
    focusShownPane: true,
    allowDuplicate: false,
    search: {},
  };
  layout.openWithSplit(destination, openOptions);
}

/**
 * On desktop, brings up and focuses a split other than this one that already
 * shows the pipeline, as records yield to a split showing them. False when
 * none does, so the caller opens it in its own split.
 */
export function focusShownPipeline(
  layout: Pick<ReturnType<typeof useSplitLayout>, 'openWithSplit'>,
  pipelineId: string,
  splits:
    | {
        paneShowing(
          content: SplitContent,
          exclude?: SplitId
        ): Pick<SplitHandle, 'id'> | undefined;
        activeSplit(): Pick<SplitHandle, 'id'> | undefined;
      }
    | undefined,
  splitHandle?: Pick<SplitHandle, 'id' | 'activate'>,
  touch = isTouchDevice()
): boolean {
  const content = crmPipelineContent(pipelineId);
  const openedFrom = splitHandle ?? splits?.activeSplit();
  if (touch || splits?.paneShowing(content, openedFrom?.id) === undefined)
    return false;
  splitHandle?.activate();
  layout.openWithSplit(content, {
    referredFrom: 'sidebar',
    activate: true,
    preferNewSplit: false,
    search: {},
    allowDuplicate: false,
    focusShownPane: true,
  });
  return true;
}

export function createAppCrmNavigation(): ReturnType<
  CrmContext['createNavigation']
> {
  const layout = useSplitLayout();
  const panel = useSplitPanel();
  const router = useOptionalSplitRouter();
  return {
    splitId: panel?.handle.id,
    openWithSplit: (target, options) => {
      openCrmRecordWithSplit(
        layout,
        target,
        options,
        globalSplitManager(),
        panel?.handle
      );
    },
    canOpenInNewSplit: () => globalSplitManager()?.canAppendSplit() ?? false,
    canOpenInNewTab,
    focusActiveSplit: () => globalSplitManager()?.returnFocus(),
    focusShownPipeline: (pipelineId) =>
      focusShownPipeline(
        layout,
        pipelineId,
        globalSplitManager(),
        panel?.handle
      ),
    openPipeline: (pipelineId, options) => {
      const content = crmPipelineContent(pipelineId);
      if (options.newTab) {
        openInNewTab(() =>
          layout.openWithSplit(content, {
            referredFrom: 'sidebar',
            activate: true,
          })
        );
        return;
      }
      // Through the router, as records open: Customers is open in this
      // split, so a plain open would reuse it, and a split already showing
      // the pipeline comes forward instead of a second one.
      layout.openWithSplit(content, {
        referredFrom: 'sidebar',
        activate: true,
        preferNewSplit: true,
        search: {},
        allowDuplicate: false,
        focusShownPane: true,
      });
    },
    openEntity: (entity, options) => {
      fireAndForget(
        openEntityInSplitFromUnifiedList(entity, {
          openInNewSplit: options?.newSplit,
          splitHandle: panel?.handle,
        }),
        'open-entity-in-split'
      );
    },
    leaveDeleted: async (deleted) => {
      if (router) await leaveDeletedRecords(router, deleted);
    },
  };
}
