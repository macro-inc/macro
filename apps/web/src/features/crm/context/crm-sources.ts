import type { Accessor } from 'solid-js';
import type { CrmCompany } from '../core/company';
import type { CrmContact } from '../core/contact';
import type {
  DeletedRecords,
  DeletionDone,
  DeletionPreview,
  RemovalDone,
  RemovalPreview,
  RemovalResult,
  RestoreDone,
  SharedMailbox,
  TrashRecord,
  TrashRemoval,
  TrashRemovalDetail,
} from '../core/mailbox-removal';
import type { CrmListConfig } from '../core/navigation';
import type {
  PrivacyChangeFailure,
  RecordPrivacy,
  RecordPrivacyAnswer,
  RecordPrivacyKind,
} from '../core/record-privacy';
import type { CrmViewConfig } from '../core/saved-view';
import type {
  CrmPermissions,
  CrmTeamRole,
  TeamCrmConfig,
  TeamCrmConfigPatch,
  TeamCrmSavedView,
} from '../core/team-config';

/** Query availability without exposing a cache client or transport result. */
export type CrmQuery<T> = {
  readonly data: T | undefined;
  readonly isPending: boolean;
  readonly isSuccess: boolean;
  readonly isLoading: boolean;
  readonly isError: boolean;
  refetch(): Promise<unknown>;
};
/** Who sees a record, read only while its control is open. */
export type RecordPrivacySource = {
  loading(): boolean;
  failed(): boolean;
  answer(): RecordPrivacyAnswer | undefined;
  retry(): void;
};

/** Changes who sees a record and says why it didn't, when it didn't. */
export type RecordPrivacyCommands = {
  pending(): boolean;
  change(
    record: { kind: RecordPrivacyKind; id: string },
    visibility: RecordPrivacy
  ): Promise<
    | { ok: true; answer: RecordPrivacyAnswer }
    | { ok: false; failure: PrivacyChangeFailure }
  >;
};

/** Creates many companies, refreshing CRM listings once at the end. */
export type CompanyImporter = {
  /** `exists` when the team already tracks the domain. */
  create(input: {
    name: string;
    domain: string;
  }): Promise<'created' | 'exists'>;
  refresh(): Promise<void>;
};

export type CrmMutation<Input, Output = unknown> = {
  readonly isPending: boolean;
  mutate(
    input: Input,
    options?: {
      onSuccess?: (value: Output) => void;
      onError?: (error: Error) => void;
      onSettled?: () => void;
    }
  ): void;
  mutateAsync(input: Input): Promise<Output>;
};
export type CompanySource = {
  query: CrmQuery<unknown>;
  company: Accessor<CrmCompany | undefined>;
};
/** Which of a company's contacts its Team list shows. */
export type CompanyContactsFilter = {
  companyId: string;
  archived: boolean;
  /** Trimmed search text; empty lists every contact. */
  search: string;
};
/** A company's Team list, read a page at a time. */
export type CompanyContactsSource = {
  /** The loaded rows, in the server's order, each contact once. */
  readonly contacts: CrmContact[];
  /**
   * The search the loaded rows answer; a placeholder's rows answer an
   * earlier one. `undefined` while nothing is loaded.
   */
  readonly loadedSearch: string | undefined;
  /**
   * True until the first page of the filter is readable, and again while a
   * failed list is read again.
   */
  readonly isPending: boolean;
  /** Rows of the previous search stay on screen while this one loads. */
  readonly isSearching: boolean;
  /**
   * The first page or a refetch failed, and is not being read again; a failed
   * continuation is not one.
   */
  readonly isError: boolean;
  readonly hasNextPage: boolean;
  readonly isFetchingNextPage: boolean;
  /** A continuation page failed; the loaded pages remain current. */
  readonly isFetchNextPageError: boolean;
  fetchNextPage(): Promise<unknown>;
  refetch(): Promise<unknown>;
};
export type ContactSource = CrmQuery<CrmContact>;
export type TeamSource = CrmQuery<{
  team: { id: string; crm_enabled: boolean };
  members: { user_id: string; role: CrmTeamRole }[];
} | null>;
export type TeamConfigSource = {
  config: Accessor<TeamCrmConfig>;
  isLoading: Accessor<boolean>;
  isError: Accessor<boolean>;
  update: CrmMutation<TeamCrmConfigPatch>;
};
/**
 * Removing what only one mailbox added, deleting records, and the Trash they
 * go to. Each `create*` read runs only while its `enabled` is true.
 */
export type MailboxRemovalSource = {
  /** Every mailbox that shares or has shared with the team; admins only. */
  createSharedMailboxes(enabled: Accessor<boolean>): CrmQuery<SharedMailbox[]>;
  /** Every removal for an admin, the caller's own for a member. */
  createTrash(enabled: Accessor<boolean>): CrmQuery<TrashRemoval[]>;
  /** `null` once the removal is gone: restored, deleted, or not the caller's. */
  createTrashRemoval(
    removalId: Accessor<string | undefined>
  ): CrmQuery<TrashRemovalDetail | null>;
  preview(linkId: string): Promise<RemovalResult<RemovalPreview>>;
  /** Removes what `preview` counted; `requestKey` stays the same for retries. */
  remove(input: {
    preview: RemovalPreview;
    requestKey: string;
  }): Promise<RemovalResult<RemovalDone>>;
  previewDeletion(
    records: TrashRecord[]
  ): Promise<RemovalResult<DeletionPreview>>;
  /** Deletes what `previewDeletion` counted; `requestKey` stays the same for retries. */
  deleteRecords(input: {
    preview: DeletionPreview;
    blockDomains: boolean;
    requestKey: string;
  }): Promise<RemovalResult<DeletionDone>>;
  /**
   * Reads again what a deletion made elsewhere changed, as `deleteRecords`
   * does after its own: an agent's deletion the user approved in its card.
   */
  refreshAfterDeletion(deleted: DeletedRecords): void;
  /** Restores the records named, or every record of the removal. */
  restore(input: {
    removalId: string;
    records?: TrashRecord[];
  }): Promise<RemovalResult<RestoreDone>>;
};
export type CrmCapabilities = {
  role: Accessor<CrmTeamRole | undefined>;
  permissions: Accessor<CrmPermissions>;
  isLoading: Accessor<boolean>;
  canEditCrm: Accessor<boolean>;
  canEditStages: Accessor<boolean>;
  canMoveClosedDeals: Accessor<boolean>;
  canDeleteRecords: Accessor<boolean>;
};

import type { DealStage } from '../core/stages';

export type PersonalCrmView = {
  id: string;
  name: string;
  config: CrmViewConfig;
};
export type PersonalViewsSource = {
  views: Accessor<PersonalCrmView[]>;
  defaultView: Accessor<PersonalCrmView | undefined>;
  isLoading: Accessor<boolean>;
  create: CrmMutation<{ name: string; config: CrmViewConfig }>;
  rename: CrmMutation<{ id: string; name: string }>;
  remove: CrmMutation<{ id: string }>;
  setDefault: CrmMutation<{ id: string | undefined }>;
};
export type TeamViewsSource = {
  views: Accessor<TeamCrmSavedView[]>;
  defaultViewId: Accessor<string | undefined>;
  defaultView: Accessor<TeamCrmSavedView | undefined>;
  add(name: string, config: CrmViewConfig): void;
  remove(id: string): void;
  setDefault(id: string | undefined): void;
  isLoading: Accessor<boolean>;
  isSaving: Accessor<boolean>;
};
export type ListsSource = {
  query: CrmQuery<unknown>;
  lists: Accessor<{ id: string; name: string; config: CrmListConfig }[]>;
  save: CrmMutation<
    { id?: string; name: string; companyIds: string[] },
    string
  >;
  remove: CrmMutation<string>;
  setMembership: CrmMutation<{
    listId: string;
    companyId: string;
    included: boolean;
  }>;
};

export type CrmEmailScope = 'team' | 'me';
export type CrmEmailSignal = 'signal' | 'all';
/** A paged soup list: email threads, files, calls or references of a CRM record. */
export type ItemListSource = {
  /** True until the first page is readable (including disabled queries). */
  readonly isPending: boolean;
  /** False while the query is disabled, e.g. a company without domains. */
  readonly isEnabled: boolean;
  readonly isLoading: boolean;
  readonly data: { entities: import('@entity').EntityData[] } | undefined;
  readonly hasNextPage: boolean;
  readonly isFetchingNextPage: boolean;
  /**
   * The query failed, on its first page or on a refetch; distinct from an
   * empty list, and any loaded rows are no longer current.
   */
  readonly isError: boolean;
  /** A continuation page failed; the loaded pages remain current. */
  readonly isFetchNextPageError: boolean;
  fetchNextPage(): Promise<unknown>;
  refetch(): Promise<unknown>;
};
export type CrmStageInput = { id?: string | null; label: string };
export type CrmStagesResult = {
  customized: boolean;
  stages: { id: string; label: string }[];
};
/** The stages the team's new pipelines start with. */
export type DefaultStagesSource = {
  stages: Accessor<DealStage[]>;
  isCustomized: Accessor<boolean>;
  isLoading: Accessor<boolean>;
  isError: Accessor<boolean>;
  retry: () => Promise<void>;
};
export type ExportDefinition = {
  definition: { id: string; display_name: string; is_metadata: boolean };
  property_options: { id: string; value: { value: unknown } }[];
};
export type ExportDefinitionsSource = {
  readonly isPending: boolean;
  readonly isSuccess: boolean;
  readonly isError: boolean;
  readonly data: ExportDefinition[];
};

/** Refreshes canonical company projections without exposing the transport. */
export type CompanyProjectionHydration = {
  hydrateCompanies(ids: readonly string[], signal?: AbortSignal): Promise<void>;
};
