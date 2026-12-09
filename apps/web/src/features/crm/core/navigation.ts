import { t } from '@app/lib/i18n';
import type { Pipeline } from './pipeline';

/** The record types the CRM sidebar lists; ids are workspace tabs. */
export const CRM_RECORDS = [
  {
    id: 'active',
    get label() {
      return t('crm.companies');
    },
  },
  {
    id: 'people',
    get label() {
      return t('crm.people');
    },
  },
] as const;

/** Workspace feeds scoped to CRM-linked content, rather than one record. */
export const CRM_ACTIVITY_TABS = [
  {
    id: 'tasks',
    get label() {
      return t('crm.salesTasks');
    },
  },
  {
    id: 'email',
    get label() {
      return t('crm.salesEmail');
    },
  },
  {
    id: 'notes',
    get label() {
      return t('crm.salesNotes');
    },
  },
  {
    id: 'calls',
    get label() {
      return t('crm.salesCalls');
    },
  },
] as const;

export type CrmActivityTab = (typeof CRM_ACTIVITY_TABS)[number]['id'];

export function isCrmActivityTab(value: string): value is CrmActivityTab {
  return CRM_ACTIVITY_TABS.some((tab) => tab.id === value);
}
const PIPELINE_TAB_PREFIX = 'pipeline:';

/** The workspace tab that shows a pipeline. */
export function pipelineTab(pipelineId: string): string {
  return `${PIPELINE_TAB_PREFIX}${pipelineId}`;
}

/** The pipeline a workspace tab shows, if any. */
export function pipelineIdOfTab(tab: string | undefined): string | undefined {
  return tab?.startsWith(PIPELINE_TAB_PREFIX)
    ? tab.slice(PIPELINE_TAB_PREFIX.length)
    : undefined;
}

/** The pipeline Customers opens on without CRM access: the last opened, else the first listed. */
export function landingPipeline(
  pipelines: readonly Pipeline[],
  lastOpened: string | undefined
): Pipeline | undefined {
  return (
    pipelines.find((pipeline) => pipeline.id === lastOpened) ?? pipelines[0]
  );
}

export type CrmListConfig = {
  kind: 'crm-list';
  teamId: string;
  companyIds: string[];
};

export function isCrmListConfig(value: unknown): value is CrmListConfig {
  if (typeof value !== 'object' || value === null) return false;
  return (
    'kind' in value &&
    value.kind === 'crm-list' &&
    'teamId' in value &&
    typeof value.teamId === 'string' &&
    'companyIds' in value &&
    Array.isArray(value.companyIds) &&
    value.companyIds.every((id: unknown) => typeof id === 'string')
  );
}

/** Whether a company's last interaction falls within the past week. */
export function isRecentlyActive(
  updatedAt: string | Date | null | undefined,
  now = Date.now()
) {
  if (!updatedAt) return false;
  const timestamp = new Date(updatedAt).getTime();
  if (!Number.isFinite(timestamp)) return false;
  const age = now - timestamp;
  return age >= 0 && age <= 7 * 86400000;
}

export type OpenTriggerEvent = {
  metaKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  button?: number;
};

/** Whether a click or key press asks for split or tab navigation instead of opening in place. */
export function isModifiedOpenEvent(event?: OpenTriggerEvent): boolean {
  if (!event) return false;
  return (
    event.metaKey ||
    event.ctrlKey ||
    event.shiftKey ||
    event.altKey ||
    (typeof event.button === 'number' && event.button !== 0)
  );
}

/**
 * Decides whether a CRM list or pipeline row opens through the workspace route
 * or hands off to split navigation (for Shift-click, modified clicks, or touch).
 */
export function createCrmRecordOpeners(deps: {
  isAccessDenied: () => boolean;
  isInlinePreview: () => boolean;
  focusRow: (id: string) => void;
  showRecord: (record: {
    type: 'company' | 'contact';
    id: string;
    name: string;
  }) => void;
  openWithSplit: (
    target: { type: 'company' | 'contact'; id: string },
    options: { activate: boolean; preferNewSplit: boolean }
  ) => void;
}) {
  const openListRecord = (
    entity: { type: string; id: string; name: string },
    event?: OpenTriggerEvent
  ): boolean => {
    if (deps.isAccessDenied() || isModifiedOpenEvent(event)) return false;
    let type: 'company' | 'contact' | undefined;
    if (entity.type === 'crm_company') type = 'company';
    else if (entity.type === 'crm_contact') type = 'contact';
    if (!type) return false;
    deps.focusRow(entity.id);
    deps.showRecord({ type, id: entity.id, name: entity.name });
    return true;
  };

  const openPipelineRecord = (
    record: { type: 'company' | 'contact'; id: string },
    event?: OpenTriggerEvent
  ) => {
    if (deps.isInlinePreview() && !event?.shiftKey) {
      deps.showRecord({ ...record, name: '' });
      return;
    }
    deps.openWithSplit(record, {
      activate: true,
      preferNewSplit: Boolean(event?.shiftKey),
    });
  };
  return { openListRecord, openPipelineRecord };
}
