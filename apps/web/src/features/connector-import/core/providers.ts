import { t } from '@app/lib/i18n';
import type { RemoteFlag } from '@core/constant/featureFlags';
import type { ImportSource } from '@service-cognition/import';
import type { Component, JSX } from 'solid-js';

export type ImportIcon = Component<JSX.SvgSVGAttributes<SVGSVGElement>>;

/** The Macro surface an import fills: Drive, Tasks, the CRM, or Channels. */
export type ImportCategory = 'files' | 'tasks' | 'crm' | 'channels';

export type ImportProvider = {
  /** Catalog integration id; also keys the provider's connection state. */
  appSlug: string;
  name: string;
  /** What comes over, in a few words. */
  detail: string;
  icon: ImportIcon;
  /**
   * The import ledger source the agent records copies under, so the user
   * and teammates are never handed a duplicate.
   */
  ledger?: ImportSource;
  /** A rollout flag the row waits on; without it the row is always offered. */
  flag?: RemoteFlag;
  /**
   * A rollout flag the row's `ledger` import waits on. While it is off the
   * row is still offered, as an agent-led import without the ledger.
   */
  ledgerFlag?: RemoteFlag;
};

type ImportCategoryCopy = {
  /** Sidebar card heading. */
  headline: string;
  /** Sidebar card body; names the leading providers. */
  pitch: string;
  /** Sidebar card button and dialog title. */
  action: string;
  dialogDescription: string;
  /** The sidebar card's dismiss button. */
  dismissLabel: string;
  /** The dialog's list of apps. */
  appsLabel: string;
  /** Plural noun for imported items, as used in agent prompts. */
  items: string;
  /** Where imported items land, as used in agent prompts. */
  destination: string;
};

export type ImportCategoryConfig = ImportCategoryCopy & {
  category: ImportCategory;
  providers: readonly ImportProvider[];
};

/** Shown on every card and dialog; grounded in Macro's security page. */
export function importSecurityNote(): string {
  return t('connectorImport.securityNote');
}
