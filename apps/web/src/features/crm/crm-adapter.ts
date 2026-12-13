import { propertyValueLabel } from '@app/features/activity/queries/property-value';
import { openChatWithAgent } from '@app/features/chat/ChatWithAgentButton';
import { useCreateContext } from '@app/features/command/context/create-context';
import {
  useCrmCompanyPickerSearch,
  useQuickAccessCrmCompaniesQuery,
  useQuickAccessCrmContactsQuery,
} from '@app/features/crm/crm-search';
import { composeEmail } from '@app/features/email-view/compose-email';
import { openAddInboxFlow } from '@app/features/inbox/AddInboxFlow';
import { withEntityNotifications } from '@app/features/soup/entity-notifications';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { toast } from '@core/component/Toast/Toast';
import {
  enableCrmLists,
  enableCrmMultiInbox,
  enableCrmPhoneNumbers,
  enableCrmPrivateRecords,
  enableCrmRecordDeletion,
} from '@core/constant/featureFlags';
import { useSettingsState } from '@core/constant/SettingsState';
import { useUserId } from '@core/context/user';
import { useProfilePictureUrl } from '@core/signal/profilePicture';
import { emailToMacroId, getInitialsFromName } from '@core/user';
import { idToEmail } from '@core/user/util';
import { openFilePicker } from '@core/util/filePicker';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazy } from '@core/util/lazy';
import { resolveUploadContentType } from '@core/util/uploadContentType';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import type { EntityData } from '@entity';
import { useAllProperties } from '@property/editor/hooks/useAllProperties';
import { useTagSets, useTagSetsReady } from '@property/tags/tag-sets-context';
import { useEmailLinksQuery, usePrimaryEmailLinkId } from '@queries/email/link';
import { queryReadyGate } from '@queries/gate';
import { useListPropertiesQuery } from '@queries/properties/definitions';
import { type SoupItemsQuery, useSoupItemsQuery } from '@queries/soup/items';
import {
  invalidateUserTeams,
  useCurrentTeamQuery,
  useIsTeamAdmin,
} from '@queries/team/teams';
import { patchTeamCrmSettings } from '@service-auth/crm';
import { cognitionApiServiceClient } from '@service-cognition/client';
import { searchClient } from '@service-search/client';
import { waitForStaticFileUpload } from '@service-static-files/wait-for-upload';
import { storageServiceClient } from '@service-storage/client';
import {
  crmAccessAuthority,
  crmAccessState,
} from '@service-storage/crm-access-authority';
import { crmEmailPolicyClient } from '@service-storage/crm-email-policy';
import { crmEmailPrivacyClient } from '@service-storage/crm-email-privacy';
import { crmMailboxRemovalClient } from '@service-storage/crm-mailbox-removal';
import {
  getGraphqlSoupClient,
  hasGraphqlCacheHost,
} from '@service-storage/graphql-soup';
import { useNavigate } from '@solidjs/router';
import { useQueryClient } from '@tanstack/solid-query';
import { createMemo } from 'solid-js';
import { createTagFacetContext } from '../soup';
import { createCrmActivityFilters } from './activity-filters-adapter';
import { createCrmActivityState } from './activity-state-adapter';
import { createAddToPipelineSource } from './add-to-pipeline-adapter';
import type { CrmContext } from './context/crm-context';
import type { ItemListSource } from './context/crm-sources';
import {
  openCreateCompanyModal,
  openCreateContactModal,
} from './creation-adapter';
import { downloadCrmCsv } from './download-adapter';
import { EmailThreadMention } from './email-thread-mention';
import {
  copyCrmLink,
  copyCrmPipelineLink,
  copyCrmRecordLink,
  copyCrmViewLink,
  createAppCrmNavigation,
} from './navigation-adapter';
import {
  PipelineDatabaseEditor,
  PipelineShare,
  sharePipeline,
} from './pipeline-adapter';
import { createCrmPipelineEntries } from './pipeline-entries-adapter';
import { createLastPipeline } from './primitives/last-pipeline';
import { createCrmPermissions } from './primitives/team-config';
import { readCrmAgainWhenAccessReturns } from './queries/access-return';
import { useCrmActivityQuery } from './queries/activity';
import { crmActivityItemMatches } from './queries/activity-options';
import {
  createCompanyImporter,
  useCompanyQuery,
  useCreateCompanyMutation,
  useCreateContactMutation,
  useEditCompanyDomainMutation,
  useSetCompanyHiddenMutation,
  useSetCompanyLogoMutation,
  useSetCompanyNameMutation,
} from './queries/companies';
import { useCompanyContactsQuery } from './queries/company-contacts';
import { useCompanyEmailsQuery } from './queries/company-emails';
import { findCrmCompanies } from './queries/company-search';
import {
  useSetContactCompanyMutation,
  useSetContactEmailMutation,
} from './queries/contact-edit';
import { useContactEmailsQuery } from './queries/contact-emails';
import {
  useContactQuery,
  useSetContactHiddenMutation,
  useSetContactLinkedinMutation,
  useSetContactNameMutation,
  useSetContactPhonesMutation,
  useSetContactRoleMutation,
} from './queries/contacts';
import { createEmailPolicySource } from './queries/email-policy';
import { createEmailPrivacySource } from './queries/email-privacy';
import { fetchCrmExportCompanies } from './queries/export';
import { useCrmLists } from './queries/lists';
import { createMailboxRemovalSource } from './queries/mailbox-removal';
import { createMergeCommands } from './queries/merges';
import { createPipelineEntriesQuery } from './queries/pipeline-entries';
import { createPipelineTransfer } from './queries/pipeline-transfer';
import {
  createPipelinesSource,
  createPipelineTrashSource,
} from './queries/pipelines';
import {
  recordListFailure,
  useRecordCallsQuery,
  useRecordFilesQuery,
  useRecordReferencesQuery,
} from './queries/record-items';
import {
  createRecordPrivacyCommands,
  createRecordPrivacySource,
  readRecordPrivacy,
} from './queries/record-privacy';
import { withReadyGate } from './queries/record-ready-gate';
import { keepCrmReadsCurrent } from './queries/remote-edits';
import { usePersonalCrmViews, useTeamCrmViews } from './queries/saved-views';
import { usePatchTeamCrmSettingsMutation } from './queries/settings-commands';
import {
  useCrmDefaultStages,
  useReplaceCrmStagesMutation,
  useResetCrmStagesMutation,
} from './queries/stages';
import { useTeamCrmConfig } from './queries/team-config';
import {
  useCrmContactSearch,
  useCrmContactsSharingAddresses,
} from './record-adapter';
import { ShareCrmRecord } from './share-record-adapter';
import { crmTaskComposerContext } from './task-composer';

// Loaded on demand: the Tasks list imports soup, which imports CRM entry points.
const CrmRecordTasks = lazy(async () => ({
  default: (await import('./record-tasks-adapter')).CrmRecordTasks,
}));

// Loaded on demand, like the Tasks tab: the Projects list pulls in projects.
const CrmRecordProjects = lazy(async () => ({
  default: (await import('./record-projects-adapter')).CrmRecordProjects,
}));

// Loaded on demand, like the Tasks tab: the activity views pull in soup.
const CrmRecordActivity = lazy(async () => ({
  default: (await import('./record-activity-adapter')).CrmRecordActivity,
}));

const CrmActivityTasks = lazy(async () => ({
  default: (await import('./activity-tasks-adapter')).CrmActivityTasks,
}));

// Team › Members owns the roster and its CRM access switch.
const CrmMemberAccess = lazy(async () => ({
  default: (await import('@app/features/settings/views/crm-member-access'))
    .CrmMemberAccessSection,
}));

/**
 * Soup rows carry raw notification arrays; `ListEntity` reads them through
 * an accessor bound to the app's notification source, as other lists do.
 */
function withRowNotifications(
  source: SoupItemsQuery,
  matches?: (entity: EntityData) => boolean
): ItemListSource {
  const notificationSource = useGlobalNotificationSource();
  // Reading `data` before the first page resolves would suspend the tab.
  const data = createMemo(() =>
    queryReadyGate(source)
      ? {
          entities: source.data.entities
            .filter((entity) => !matches || matches(entity))
            .map((entity) =>
              withEntityNotifications(entity, notificationSource)
            ),
        }
      : undefined
  );
  return {
    get isPending() {
      return source.isPending;
    },
    get isEnabled() {
      return source.isEnabled;
    },
    get isLoading() {
      return source.isLoading;
    },
    get data() {
      return data();
    },
    get hasNextPage() {
      return source.hasNextPage;
    },
    get isFetchingNextPage() {
      return source.isFetchingNextPage;
    },
    get isError() {
      return recordListFailure(source).isError;
    },
    get isFetchNextPageError() {
      return recordListFailure(source).isFetchNextPageError;
    },
    fetchNextPage: () => source.fetchNextPage(),
    refetch: () => source.refetch(),
  };
}

/** Only this app-facing adapter constructs production capabilities. */
const LAST_PIPELINE = createUserScopedStorage('macro:crm:last-pipeline');

export function createAppCrmContext(): CrmContext {
  const settings = useSettingsState();
  const deps = {
    client: useQueryClient(),
    storage: storageServiceClient,
    feedback: toast,
    hasLiveCache: hasGraphqlCacheHost,
    onReadRefused: crmAccessAuthority.readAfterRefusal,
  };
  keepCrmReadsCurrent(deps.client);
  readCrmAgainWhenAccessReturns(deps.client, crmAccessAuthority.onAllowedAgain);
  const userId = useUserId();
  const multiInboxFlag = useFeatureFlag(enableCrmMultiInbox);
  const sameLinkIds = (
    left: readonly string[] | undefined,
    right: readonly string[] | undefined
  ) =>
    left === right ||
    (!!left &&
      !!right &&
      left.length === right.length &&
      left.every((id, index) => id === right[index]));
  const useOwnEmailLinkIds = () => {
    const linksQuery = useEmailLinksQuery();
    return createMemo(
      () => {
        if (!multiInboxFlag().enabled || !queryReadyGate(linksQuery))
          return undefined;
        const uid = userId();
        if (!uid) return undefined;
        return (linksQuery.data.links ?? [])
          .filter((link) => link.macro_id === uid)
          .map((link) => link.id);
      },
      undefined,
      { equals: sameLinkIds }
    );
  };
  const useConnectedEmailLinkIds = () => {
    const linksQuery = useEmailLinksQuery();
    return createMemo(
      () => {
        if (!queryReadyGate(linksQuery)) return [];
        const uid = userId();
        if (!uid) return [];
        return (linksQuery.data.links ?? [])
          .filter((link) => link.macro_id === uid && !link.needs_reauth)
          .map((link) => link.id);
      },
      undefined,
      { equals: sameLinkIds }
    );
  };
  const layout = useSplitLayout();
  const panel = useSplitPanel();
  const createContext = useCreateContext();
  const navigate = useNavigate();
  const openCreateItem = async (kind: 'notes' | 'calls') => {
    if (kind === 'calls') {
      navigate('/meet/new');
      return;
    }
    const { runCreateAction } = await import('@app/features/command/Launcher');
    runCreateAction('md', { source: 'crm' });
  };
  const createSettings = () => useTeamCrmConfig(deps);
  // Losing access retires nothing cached: opening CRM asks the server again.
  crmAccessAuthority.recheck();
  return {
    canAccess: crmAccessAuthority.allowed,
    phoneNumbers: useFeatureFlag(enableCrmPhoneNumbers),
    recordDeletion: useFeatureFlag(enableCrmRecordDeletion),
    accessState: crmAccessState,
    retryAccess: crmAccessAuthority.refresh,
    recheckAccess: crmAccessAuthority.recheck,
    createEmailPolicy: (linkId) => {
      const team = useCurrentTeamQuery();
      return createEmailPolicySource(
        {
          ...deps,
          policy: crmEmailPolicyClient,
          rewrite: {
            storage: storageServiceClient,
            search: searchClient,
            cognition: cognitionApiServiceClient,
            findCompanies: findCrmCompanies,
          },
        },
        () => (team.isSuccess ? team.data?.team.id : undefined),
        userId,
        linkId
      );
    },
    createMailboxRemoval: () => {
      const team = useCurrentTeamQuery();
      return createMailboxRemovalSource(
        { ...deps, removals: crmMailboxRemovalClient },
        () => (team.isSuccess ? team.data?.team.id : undefined),
        userId
      );
    },
    connectMailbox: () => openAddInboxFlow(),
    openBlockedDomains: () =>
      settings.openSettings('CRM', {
        target: 'blocked-domains',
        focusSelector: 'input',
      }),
    createEmailPrivacy: () => {
      const team = useCurrentTeamQuery();
      return createEmailPrivacySource(
        { ...deps, privacy: crmEmailPrivacyClient },
        () => (team.isSuccess ? team.data?.team.id : undefined),
        userId,
        usePrimaryEmailLinkId(),
        useConnectedEmailLinkIds()
      );
    },
    registerTaskComposerRecord(source) {
      if (!panel) return () => {};
      return createContext.register(panel.handle.id, () => ({
        task: crmTaskComposerContext(source()),
      }));
    },
    createPipelines: (teamId) => createPipelinesSource(deps, teamId),
    createPipelineTrash: () => {
      const team = useCurrentTeamQuery();
      return createPipelineTrashSource(deps, () =>
        team.isSuccess ? team.data?.team.id : undefined
      );
    },
    createLastPipeline: () => createLastPipeline(userId, LAST_PIPELINE),
    PipelineEditor: PipelineDatabaseEditor,
    PipelineEntries: createCrmPipelineEntries({
      graphql: getGraphqlSoupClient,
      storage: deps.storage,
    }),
    createPipelineEntriesLoading: (record) => {
      const entries = createPipelineEntriesQuery(
        getGraphqlSoupClient,
        record,
        'cache-first'
      );
      return entries.pending;
    },
    createAddToPipeline: (record) =>
      createAddToPipelineSource(
        { ...deps, graphql: getGraphqlSoupClient },
        record
      ),
    PipelineSharing: PipelineShare,
    sharePipeline,
    MemberAccess: CrmMemberAccess,
    createPipelineTransfer: (pipeline) =>
      createPipelineTransfer(deps, pipeline),
    feedback: toast,
    downloadCsv: downloadCrmCsv,
    createContactPhoto: (email) =>
      useProfilePictureUrl(emailToMacroId(email))[0],
    contactInitials: getInitialsFromName,
    userEmail: idToEmail,
    createNavigation: createAppCrmNavigation,
    EmailThreadMention,
    copyRecordLink: copyCrmRecordLink,
    copyViewLink: copyCrmViewLink,
    copyPipelineLink: copyCrmPipelineLink,
    copyWebsiteLink: copyCrmLink,
    listsEnabled() {
      const flag = useFeatureFlag(enableCrmLists);
      return () => flag().enabled;
    },
    privateRecordsEnabled() {
      const flag = useFeatureFlag(enableCrmPrivateRecords);
      return () => flag().enabled;
    },
    createRecordPrivacy: (record, enabled) =>
      createRecordPrivacySource(deps, record, enabled),
    changeRecordPrivacy: () => createRecordPrivacyCommands(deps),
    readRecordPrivacy: (record) => readRecordPrivacy(deps, record),
    createCompanyEmails: (record, scope, signal, pageSize) =>
      withRowNotifications(
        useCompanyEmailsQuery(
          useSoupItemsQuery,
          record,
          scope,
          signal,
          usePrimaryEmailLinkId(),
          pageSize,
          useOwnEmailLinkIds()
        )
      ),
    createContactEmails: (record, scope, signal, pageSize) =>
      withRowNotifications(
        useContactEmailsQuery(
          useSoupItemsQuery,
          record,
          scope,
          signal,
          usePrimaryEmailLinkId(),
          pageSize,
          useOwnEmailLinkIds()
        )
      ),
    openCreateItem: (kind) => fireAndForget(openCreateItem(kind), 'crm'),
    openEmailComposer: (recipient) => {
      let recipients: string[] | undefined;
      if (typeof recipient === 'string') recipients = [recipient];
      else if (recipient) recipients = [...recipient];
      composeEmail(layout.openWithSplit, undefined, recipients);
    },
    ShareRecord: ShareCrmRecord,
    openRecordChat: (record) => fireAndForget(openChatWithAgent(record), 'crm'),
    createActivity: (tab, options) => {
      const tags = useTagSets();
      const tagsReady = useTagSetsReady();
      const facetContext = createMemo(() => createTagFacetContext(tags()));
      return withRowNotifications(
        useCrmActivityQuery(
          useSoupItemsQuery,
          tab,
          userId,
          options,
          facetContext,
          tagsReady
        ),
        options
          ? (entity) =>
              crmActivityItemMatches(entity, tab(), options(), facetContext())
          : undefined
      );
    },
    createActivityState: createCrmActivityState,
    createActivityFilters: createCrmActivityFilters,
    ActivityTasks: CrmActivityTasks,
    openTaskComposer: (options) =>
      layout.popoverSplit({
        type: 'component',
        id: 'task-compose',
        params: {
          initialDueDate: options?.dueDate,
          composerContext:
            options?.composerContext ??
            (panel
              ? createContext.snapshot('task', panel.handle.id)
              : undefined),
        },
      }),
    createRecordFiles: (scope) =>
      withRowNotifications(useRecordFilesQuery(useSoupItemsQuery, scope)),
    createRecordCalls: (scope) =>
      withRowNotifications(useRecordCallsQuery(useSoupItemsQuery, scope)),
    createRecordReferences: (scope) =>
      withRowNotifications(useRecordReferencesQuery(useSoupItemsQuery, scope)),
    RecordTasks: CrmRecordTasks,
    RecordProjects: CrmRecordProjects,
    RecordActivity: CrmRecordActivity,
    createMergeCommands: (recordType) => createMergeCommands(deps, recordType),
    createPropertyValueLabel: () => {
      const definitions = useAllProperties();
      return (propertyId, value) =>
        propertyValueLabel(
          value,
          definitions().find((definition) => definition.id === propertyId)
        );
    },
    createSettingsCommands: () =>
      usePatchTeamCrmSettingsMutation({
        ...deps,
        patch: patchTeamCrmSettings,
        invalidateTeams: invalidateUserTeams,
      }),
    createDefaultStages: () => useCrmDefaultStages(deps),
    createReplaceStages: () => useReplaceCrmStagesMutation(deps),
    createResetStages: () => useResetCrmStagesMutation(deps),
    exportCompanies: fetchCrmExportCompanies,
    createCompanySuggestions: useQuickAccessCrmCompaniesQuery,
    createCompanySearch: useCrmCompanyPickerSearch,
    createContactSuggestions: useQuickAccessCrmContactsQuery,
    createContactSearch: useCrmContactSearch,
    createContactsSharingAddresses: useCrmContactsSharingAddresses,
    createExportDefinitions(enabled) {
      const query = useListPropertiesQuery(
        () => ({
          scope: 'all',
          includeOptions: true,
          forEntityType: 'COMPANY',
        }),
        enabled
      );
      return {
        get isPending() {
          return query.isPending;
        },
        get isSuccess() {
          return query.isSuccess;
        },
        get isError() {
          return query.isError;
        },
        get data() {
          return (query.data ?? []).map((entry) =>
            'definition' in entry
              ? entry
              : { definition: entry, property_options: [] }
          );
        },
      };
    },
    openCreateCompany: openCreateCompanyModal,
    openCreateContact: openCreateContactModal,
    userId,
    isTeamAdmin: useIsTeamAdmin,
    createCompanySource: (...args) => useCompanyQuery(deps, ...args),
    createCompanyContactsSource: (...args) =>
      useCompanyContactsQuery(deps, ...args),
    createContactSource: (...args) =>
      withReadyGate(useContactQuery(deps, ...args)),
    createTeamSource: useCurrentTeamQuery,
    createTeamConfigSource: createSettings,
    createCapabilities: () =>
      createCrmPermissions(userId, useCurrentTeamQuery(), createSettings()),
    createPersonalViews: () => usePersonalCrmViews(deps),
    createTeamViews: () => useTeamCrmViews(deps, userId, createSettings()),
    createLists: (teamId) => useCrmLists(deps, teamId),
    createCompany: (...args) => useCreateCompanyMutation(deps, ...args),
    createCompanyImporter: () => createCompanyImporter(deps),
    createContact: (...args) => useCreateContactMutation(deps, ...args),
    renameCompany: (...args) => useSetCompanyNameMutation(deps, ...args),
    changeCompanyLogo: () =>
      useSetCompanyLogoMutation(deps, async (file) => {
        const { createStaticFile } = await import('@core/util/create');
        const fileId = await createStaticFile(file);
        await waitForStaticFileUpload(fileId);
        return fileId;
      }),
    chooseCompanyLogo: (onChoose) =>
      openFilePicker(
        {
          acceptedMimeTypes: [
            'image/png',
            'image/jpeg',
            'image/webp',
            'image/gif',
          ],
          acceptedFileExtensions: ['png', 'jpg', 'jpeg', 'webp', 'gif'],
        },
        (files) => {
          const file = files[0];
          if (!file) return;
          if (
            !['image/png', 'image/jpeg', 'image/webp', 'image/gif'].includes(
              resolveUploadContentType(file) ?? ''
            ) ||
            !file.size ||
            file.size > 2 * 1024 * 1024
          ) {
            deps.feedback.failure(t('crmRecord.logoFormat'));
            return;
          }
          onChoose(file);
        }
      ),
    renameContact: (...args) => useSetContactNameMutation(deps, ...args),
    editContactEmail: () => useSetContactEmailMutation(deps),
    editContactCompany: () => useSetContactCompanyMutation(deps),
    editContactLinkedin: () => useSetContactLinkedinMutation(deps),
    editContactRole: () => useSetContactRoleMutation(deps),
    editContactPhones: () => useSetContactPhonesMutation(deps),
    editCompanyDomain: () => useEditCompanyDomainMutation(deps),
    hideCompany: (...args) => useSetCompanyHiddenMutation(deps, ...args),
    hideContact: (...args) => useSetContactHiddenMutation(deps, ...args),
  };
}
