import type { ListFilterGroup } from '@app/components/view-shell';
import type { CrmCompanyEntity } from '@entity';
import {
  type Accessor,
  type Component,
  createContext,
  useContext,
} from 'solid-js';
import type { SetStoreFunction, Store } from 'solid-js/store';
import type { CrmActivityViewState } from '../core/activity-view';
import type { CompanyDomainChange } from '../core/company';
import type { ContactEmailChange, CrmContact } from '../core/contact';

export type ActivityFilters = {
  groups: Accessor<ListFilterGroup<string, string>[]>;
  activeCount: Accessor<number>;
  isSelected(group: string, option: string): boolean;
  selectedIds(group: string): string[];
  setSelected(group: string, option: string, selected: boolean): void;
  clear(): void;
};

import type {
  EmailPrivacy,
  EmailPrivacyChange,
  ExcludedThreads,
} from '../core/email-privacy';
import type { DeletedRecords } from '../core/mailbox-removal';
import type { MergeCommands, MergeRecordType } from '../core/merge';
import type { CrmActivityTab } from '../core/navigation';
import type { Pipeline } from '../core/pipeline';
import type { PipelineEntryRecord } from '../core/pipeline-entry';
import type {
  CompanyRecordScope,
  ContactRecordScope,
  CrmRecordScope,
  CrmTaskRecord,
} from '../core/record';
import type {
  RecordPrivacyAnswer,
  RecordPrivacyKind,
} from '../core/record-privacy';
import type {
  CompanyContactsFilter,
  CompanyContactsSource,
  CompanyImporter,
  CompanySource,
  ContactSource,
  CrmCapabilities,
  CrmEmailScope,
  CrmEmailSignal,
  CrmMutation,
  CrmQuery,
  CrmStageInput,
  CrmStagesResult,
  DefaultStagesSource,
  ExportDefinitionsSource,
  ItemListSource,
  ListsSource,
  MailboxRemovalSource,
  PersonalViewsSource,
  RecordPrivacyCommands,
  RecordPrivacySource,
  TeamConfigSource,
  TeamSource,
  TeamViewsSource,
} from './crm-sources';
import type { EmailPolicySource } from './email-policy';
import type {
  AddToPipelineSource,
  LastPipeline,
  PipelineEditor,
  PipelineEntriesView,
  PipelineSharing,
  PipelinesSource,
  PipelineTransfer,
  PipelineTrashSource,
} from './pipelines';

/** The record a Share sends, as its message names it. */
export type CrmShareRecord = {
  type: 'company' | 'contact';
  id: string;
  name: string;
};

export type CrmContext = {
  /** Admitted record data; pending/error stay gated. Pipeline grants are separate. */
  canAccess: Accessor<boolean>;
  phoneNumbers: Accessor<{ enabled: boolean; loading: boolean }>;
  /** Delete for companies and people. */
  recordDeletion: Accessor<{ enabled: boolean; loading: boolean }>;
  accessState: Accessor<'pending' | 'allowed' | 'denied' | 'error'>;
  retryAccess(): Promise<unknown>;
  /** Reads access again as CRM or a record opens, unless the last answer is recent. */
  recheckAccess?(): void;
  createEmailPolicy(linkId?: Accessor<string | undefined>): EmailPolicySource;
  /** Removing what only one mailbox added, and the CRM Trash. */
  createMailboxRemoval(): MailboxRemovalSource;
  /** Opens the app's add-inbox flow; never changes CRM email consent. */
  connectMailbox(): void;
  /** Opens the team’s Blocked domains list in CRM settings. */
  openBlockedDomains(): void;
  /** Owner-scoped email reference, available independently of CRM viewing access. */
  EmailThreadMention: Component<{
    threadId: string;
    subject: string;
    onOpened?: () => void;
  }>;
  createEmailPrivacy(): {
    createExcludedThreads(
      after: Accessor<string | undefined>
    ): CrmQuery<ExcludedThreads>;
    query: CrmQuery<EmailPrivacy>;
    update: CrmMutation<EmailPrivacyChange, EmailPrivacy>;
  };
  createPipelines(teamId: Accessor<string | undefined>): PipelinesSource;
  /** The current team's pipelines the viewer trashed, for the CRM Trash. */
  createPipelineTrash(): PipelineTrashSource;
  createLastPipeline(): LastPipeline;
  PipelineEditor: PipelineEditor;
  PipelineEntries: PipelineEntriesView;
  /**
   * Whether the record's Pipelines card has yet to answer. Reads the card's
   * own query cache-first, so it sends no request of its own.
   */
  createPipelineEntriesLoading(
    record: Accessor<PipelineEntryRecord>
  ): Accessor<boolean>;
  /** Call when the record page's Add to pipeline menu first opens. */
  createAddToPipeline(
    record: Accessor<PipelineEntryRecord>
  ): AddToPipelineSource;
  PipelineSharing: PipelineSharing;
  /** Opens the share dialog the pipeline's Sharing button opens; resolves once it closes. */
  sharePipeline(pipeline: Pipeline): Promise<void>;
  /** CRM settings' Who can use CRM; renders nothing for viewers who can't change it. */
  MemberAccess: Component;
  createPipelineTransfer(pipeline: Pipeline): PipelineTransfer;
  downloadCsv(content: string, filename: string): Promise<{ saved: boolean }>;
  /** Profile picture lookup for a contact; presentation owns the fallback. */
  createContactPhoto?(email: string): Accessor<string | undefined>;
  contactInitials(name: string | null | undefined, email: string): string;
  userEmail(id: string): string;
  /** Copy links resolve to whether they copied; failures toast. */
  copyViewLink(
    config: import('../core/saved-view').CrmViewConfig
  ): Promise<boolean>;
  copyPipelineLink(pipelineId: string): Promise<boolean>;
  copyRecordLink(target: {
    type: 'company' | 'contact';
    id: string;
  }): Promise<boolean>;
  copyWebsiteLink(url: string): Promise<boolean>;
  createNavigation(): {
    splitId: string | undefined;
    openWithSplit(
      target: { type: 'company' | 'contact' | 'email'; id: string },
      options?: { activate?: boolean; preferNewSplit?: boolean }
    ): void;
    /** Whether there is room for another split. */
    canOpenInNewSplit(): boolean;
    /** Opens a pipeline in a new split, or a new tab where the app has tabs. */
    openPipeline(pipelineId: string, options: { newTab?: boolean }): void;
    /** Whether the app has tabs to open a pipeline in. */
    canOpenInNewTab(): boolean;
    /** Focuses the active split, for a menu that opened one once it closes. */
    focusActiveSplit(): void;
    /**
     * On desktop, brings up another split already showing the pipeline;
     * false when none does.
     */
    focusShownPipeline(pipelineId: string): boolean;
    /** Open any soup row (email, file, call, ...) in a split. */
    openEntity(
      entity: import('@entity').EntityData,
      options?: { newSplit?: boolean }
    ): void;
    /**
     * Leaves every page that shows a deleted company or person as its Back
     * does, and drops them from every split's history. Resolves once they
     * have left.
     */
    leaveDeleted(deleted: DeletedRecords): Promise<void>;
  };
  listsEnabled(): Accessor<boolean>;
  /** Whether the viewer may make records private, or share them again. */
  privateRecordsEnabled(): Accessor<boolean>;
  createRecordPrivacy(
    record: Accessor<{ kind: RecordPrivacyKind; id: string }>,
    enabled: Accessor<boolean>
  ): RecordPrivacySource;
  changeRecordPrivacy(): RecordPrivacyCommands;
  /** A fresh read of who sees a record, for a check before another change. */
  readRecordPrivacy(record: {
    kind: RecordPrivacyKind;
    id: string;
  }): Promise<RecordPrivacyAnswer>;

  feedback: {
    success(message: string, options?: { subtext?: string }): void;
    failure(message: string): void;
  };
  /** `pageSize` threads a page; a preview asks for only what it shows. */
  createCompanyEmails(
    record: Accessor<CompanyRecordScope | undefined>,
    scope: Accessor<CrmEmailScope>,
    signal: Accessor<CrmEmailSignal>,
    pageSize?: number
  ): ItemListSource;
  createContactEmails(
    record: Accessor<ContactRecordScope | undefined>,
    scope: Accessor<CrmEmailScope>,
    signal: Accessor<CrmEmailSignal>,
    pageSize?: number
  ): ItemListSource;
  /** Paged CRM-wide activity, limited to associated records. */
  createActivity(
    tab: Accessor<CrmActivityTab>,
    options?: Accessor<CrmActivityViewState>
  ): ItemListSource;
  openCreateItem(kind: 'notes' | 'calls'): void;
  /** Opens a new email split; several recipients are the To line. */
  openEmailComposer(recipient?: string | readonly string[]): void;
  /** The record's Share button, which sends it to a channel or a DM. */
  ShareRecord: Component<{ record: CrmShareRecord }>;
  /** Opens an agent split with this company or contact attached. */
  openRecordChat(record: {
    type: 'company' | 'contact';
    id: string;
    name: string;
  }): void;
  createActivityState(
    tab: CrmActivityTab
  ): readonly [
    Store<CrmActivityViewState>,
    SetStoreFunction<CrmActivityViewState>,
  ];
  createActivityFilters(
    tab: CrmActivityTab,
    state: Store<CrmActivityViewState>,
    setState: SetStoreFunction<CrmActivityViewState>
  ): ActivityFilters;
  ActivityTasks: Component<{ title?: import('solid-js').JSX.Element }>;
  openTaskComposer(
    options?: import('../../tasks-view/types').TaskCreateOptions
  ): void;
  /** Newest mounted record source wins; cleanup restores the parent record source. */
  registerTaskComposerRecord(
    source: Accessor<CrmTaskRecord | undefined>
  ): () => void;
  /** Files associated with the record or attached to its emails. */
  createRecordFiles(
    scope: Accessor<CrmRecordScope | undefined>
  ): ItemListSource;
  /** Calls associated with the record. */
  createRecordCalls(
    scope: Accessor<CrmRecordScope | undefined>
  ): ItemListSource;
  /** Items associated with the record through properties or references. */
  createRecordReferences(
    scope: Accessor<CrmRecordScope | undefined>
  ): ItemListSource;
  /**
   * The record's Tasks tab, scoped to tasks associated with it; `onFailure`
   * runs once each time its list starts failing and on its Try again.
   */
  RecordTasks: Component<{ scope: CrmRecordScope; onFailure?: () => void }>;
  /** The record's Projects tab, scoped to projects linked to it; as Tasks. */
  RecordProjects: Component<{
    scope: CrmRecordScope;
    onFailure?: () => void;
  }>;
  /** The record's Activity section in its side panel. */
  RecordActivity: Component<{
    record: { type: 'company' | 'contact'; id: string };
    order: number;
  }>;
  /** Review and commit merges of one record type; admins and owners only. */
  createMergeCommands(recordType: MergeRecordType): MergeCommands;
  /** A stored property value as text, by its property, for a merge review. */
  createPropertyValueLabel(): (
    propertyId: string,
    value: unknown
  ) => string | undefined;
  createSettingsCommands(): CrmMutation<
    { enabled: boolean; backfill?: boolean },
    { enabled: boolean }
  >;
  createDefaultStages(): DefaultStagesSource;
  createReplaceStages(): CrmMutation<CrmStageInput[], CrmStagesResult>;
  createResetStages(): CrmMutation<void>;
  createExportDefinitions(enabled: Accessor<boolean>): ExportDefinitionsSource;
  createCompanySuggestions(): {
    companies: Accessor<
      {
        id: string;
        name: string;
        domains: { domain: string }[];
        teamId?: string | null;
      }[]
    >;
    query: { readonly isLoading: boolean };
  };
  /**
   * Every company the search service matches for a typed query, page by
   * page: Quick Access keeps only the most recently updated ones.
   */
  createCompanySearch(search: Accessor<string>): {
    companies: Accessor<
      readonly {
        id: string;
        name: string;
        domains: { domain: string }[];
        teamId?: string | null;
      }[]
    >;
    isLoading: () => boolean;
    hasMore: () => boolean;
    isLoadingMore: () => boolean;
    loadMore: () => Promise<void>;
    error: () => unknown;
    retry: () => Promise<void>;
  };
  createContactSuggestions(): {
    contacts: Accessor<
      {
        id: string;
        name: string;
        email?: string | null;
        companyName?: string | null;
        teamId?: string | null;
      }[]
    >;
    query: { readonly isLoading: boolean };
  };
  /**
   * The other people in a person's team who hold one of their addresses,
   * primary or further, which the searches list one person per address for.
   */
  createContactsSharingAddresses(contactId: Accessor<string | undefined>): {
    contacts: Accessor<
      readonly {
        id: string;
        name: string;
        email?: string | null;
        /** The addresses they hold that this person holds too. */
        sharedAddresses: readonly string[];
        companyName?: string | null;
      }[]
    >;
    isLoading: () => boolean;
  };
  /**
   * Every person the server matches for a typed query, across the viewer's
   * CRM teams, page by page, one person per primary address.
   */
  createContactSearch(search: Accessor<string>): {
    contacts: Accessor<
      readonly {
        id: string;
        name: string;
        email?: string | null;
        companyName?: string | null;
        teamId?: string | null;
      }[]
    >;
    isLoading: () => boolean;
    hasMore: () => boolean;
    isLoadingMore: () => boolean;
    loadMore: () => Promise<void>;
    error: () => unknown;
    retry: () => Promise<void>;
  };
  exportCompanies(
    signal: AbortSignal,
    progress: (count: number) => void
  ): Promise<CrmCompanyEntity[]>;

  openCreateCompany(): void;
  /** Without a company, the dialog asks which company the contact joins. */
  openCreateContact(company?: { companyId: string }): void;
  userId: Accessor<string | undefined>;
  isTeamAdmin: () => Accessor<boolean>;
  createCompanySource(id: Accessor<string>): CompanySource;
  /** A company's Team list; disabled while `filter` is undefined. */
  createCompanyContactsSource(
    filter: Accessor<CompanyContactsFilter | undefined>
  ): CompanyContactsSource;
  createContactSource(id: Accessor<string>): ContactSource;
  createTeamSource(): TeamSource;
  createTeamConfigSource(): TeamConfigSource;
  createCapabilities(): CrmCapabilities;
  createPersonalViews(): PersonalViewsSource;
  createTeamViews(): TeamViewsSource;
  createLists(teamId: Accessor<string | undefined>): ListsSource;
  createCompany(
    allowQueue?: boolean
  ): CrmMutation<{ name: string; domain?: string }, { id?: string }>;
  createCompanyImporter(): CompanyImporter;
  createContact(
    allowQueue?: boolean
  ): CrmMutation<
    { companyId?: string; name: string; email?: string },
    { id?: string }
  >;
  renameCompany(): CrmMutation<{ companyId: string; name: string }>;
  changeCompanyLogo(): CrmMutation<{ companyId: string; file: File | null }>;
  chooseCompanyLogo(onChoose: (file: File) => void): void;
  renameContact(): CrmMutation<{
    contactId: string;
    companyId?: string | null;
    name: string;
  }>;
  editContactEmail(): CrmMutation<
    { contact: CrmContact; email: string; change: ContactEmailChange },
    CrmContact
  >;
  editContactCompany(): CrmMutation<
    { contact: CrmContact; companyId: string | null },
    CrmContact
  >;
  editContactPhones(): CrmMutation<
    { contactId: string; phones: string[] },
    CrmContact
  >;
  /** Null removes the link. */
  editContactLinkedin(): CrmMutation<
    { contactId: string; url: string | null },
    CrmContact
  >;
  /** Null removes the role. */
  editContactRole(): CrmMutation<
    { contactId: string; role: string | null },
    CrmContact
  >;
  editCompanyDomain(): CrmMutation<{
    companyId: string;
    domain: string;
    change: CompanyDomainChange;
  }>;
  hideCompany(): CrmMutation<{ companyId: string; hidden: boolean }>;
  hideContact(): CrmMutation<{ contactId: string; hidden: boolean }>;
};
const Context = createContext<CrmContext>();
export const CrmProvider = Context.Provider;
export function useCrmContext(): CrmContext {
  const context = useContext(Context);
  if (!context) throw new Error('CRM views require a CrmProvider');
  return context;
}
