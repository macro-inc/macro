// Endpoints deliberately NOT wrapped by the hand-written SDK, split by intent:
//
//   <service>Excluded — policy: auth/session flows, infra, app internals.
//     These are not SDK surface and are expected to stay here.
//   <service>Backlog  — debt: endpoints that DO fit the SDK's entity model
//     but have not been wrapped yet. Wrapping one means deleting it here.
//
// Both lists are hand-maintained, on purpose — never generated. When the
// backend adds an endpoint, `just coverage` fails until you wrap it or type
// it into one of these lists by hand, as a conscious decision.

import type { Sdk as AgentHarnessSdk } from '../../generated/agent-harness/sdk.gen';
import type { Sdk as AuthSdk } from '../../generated/auth/sdk.gen';
import type { Sdk as CalendarSdk } from '../../generated/calendar/sdk.gen';
import type { Sdk as CognitionSdk } from '../../generated/cognition/sdk.gen';
import type { Sdk as ConnectionSdk } from '../../generated/connection/sdk.gen';
import type { Sdk as ContactsSdk } from '../../generated/contacts/sdk.gen';
import type { Sdk as EmailSdk } from '../../generated/email/sdk.gen';
import type { Sdk as NotificationSdk } from '../../generated/notification/sdk.gen';
import type { Sdk as PropertiesSdk } from '../../generated/properties/sdk.gen';
import type { Sdk as ScheduledActionSdk } from '../../generated/scheduled-action/sdk.gen';
import type { Sdk as SearchSdk } from '../../generated/search/sdk.gen';
import type { Sdk as StaticFilesSdk } from '../../generated/static-files/sdk.gen';
import type { Sdk as StorageSdk } from '../../generated/storage/sdk.gen';
import type { Sdk as UnfurlSdk } from '../../generated/unfurl/sdk.gen';

export const agentHarnessExcluded = [
  // An agent teammate's own connected apps: called by the teammate runtime
  // (packages/teammate), not by SDK users.
  'callOwnConnectedAppTool',
  'listOwnConnectedAppTools',
  'listOwnConnectedApps',
  'searchOwnConnectedAppTools',
  'classify', // Command K inference is app-internal.
  'extract', // Command K inference is app-internal.
  'loadAgentModelsHandler',
  'discoverAgentCapabilitiesHandler',
  'previewAgentSessions',
  // Batch form of agentSessionsForPullRequest that feeds the web Reviews list.
  'agentSessionsForPullRequests',
  // Speculative page warm-up requires a signed-in user and is app-internal.
  'warmAgentSessionHandler',
  // The connect chip's continuation after an app connects is app-internal.
  'reportAgentSessionAppConnected',
  'claudeSignOut', // Computer account credentials are managed in the app.
  'createComputerScreenTicket', // Browser-only, person-only ticket for a computer's screen.
  // A teammate's People pane: its owner's read of the agent's private
  // opinions of people, refused to every program, so never SDK surface.
  'getTeammatePerson',
  'listTeammatePeople',
  'completeClaudeSignIn', // Computer account credentials are managed in the app.
  'getClaudeMode', // Computer account credentials are managed in the app.
  'startClaudeSignIn', // Computer account credentials are managed in the app.
] as const satisfies readonly (keyof AgentHarnessSdk)[];

export const agentHarnessBacklog = [
  'listTeamAgentBrowserNetworkEvents', // The teammate's Activity pane reads it in the app.
] as const satisfies readonly (keyof AgentHarnessSdk)[];

export const authExcluded = [
  'appleLogin',
  'cancelCodexLogin',
  'changePlan',
  'checkGithubLinkStatus',
  'checkGmailLinkStatus',
  'configureCodex',
  'createAiCreditCheckout',
  'createCheckoutSessionV2',
  'createGtmInviteLink',
  'createInProgressLink',
  'createMergeRequest',
  'createPortalSession',
  'createTeam',
  'createTeamInviteLink',
  // An agent's own API key is a credential managed in the app's agent settings.
  'deleteAgentApiKey',
  'deleteCursorApiKey',
  'deleteGithubLink',
  'deleteTeam',
  'deleteTeamInviteLink',
  'deleteUser',
  'disconnectCodex',
  'enrichGithubPullRequests',
  'generateEmailLink',
  'getAgentApiKey',
  'getAiBillingPlans',
  'getAiBillingSummary',
  'getCodexConnection',
  'getCursorApiKey',
  'getGithubPullRequestMergeability',
  // PR page lifecycle controls follow the existing web-only GitHub actions.
  'getGithubPullRequestMergeOptions',
  // Internal progress reader for the same web-only PR lifecycle actions.
  'getGithubPullRequestMergeStatus',
  'getGtmInviteOffer',
  'getLegacyUserPermissions',
  'getPermissions',
  // Renewal and scheduled-plan details are part of the app's billing settings.
  'getSubscriptionStatus',
  'getTeamByInviteLink',
  'getTeamInviteLink',
  'getSystemStatus',
  // Introductory offers belong to the app's subscription checkout flow.
  'getTrialEligibility',
  'getUserInvites',
  // The interface language is an app setting, not SDK surface.
  'getUserLanguage',
  'getUserLinkExists',
  'getUserName',
  'getUserNames',
  'getUserOrganization',
  'getUserPermissions',
  'getUserQuota',
  'healthHandler',
  'initGithubLink',
  'initGmailLink',
  'initOutlookLink',
  'joinTeam',
  'joinTeamByInviteLink',
  'listCodexEnvironments',
  'listCursorModels',
  'listGtmInviteLinks',
  'listSystemStatusHistory',
  'logout',
  'mergeGithubPullRequest',
  'oauth2Callback',
  'oauthRedirect',
  'passwordLogin',
  'passwordlessCallback',
  'passwordlessLogin',
  'patchTeamCrmSettings',
  'patchTeamMemberPlan',
  'patchUserGroup',
  'patchUserOnboarding',
  'patchUserTutorial',
  'pollCodexLogin',
  'purchaseAiCredits',
  'putAgentApiKey',
  'putCursorApiKey',
  'putCursorDefaultModel',
  'putProfilePicture',
  // Internal to the web app's agent signup; the token is shown in its modal.
  'agentSetup',
  'putUserLanguage',
  'redeemGtmInviteLink',
  'refresh',
  'rejectInvitation',
  'removeUserFromTeam',
  // An agent teammate's own report that it is up; the starter agent calls it.
  'reportTeamAgentOnline',
  'resendFusionauthVerifyUserEmail',
  'resolveGtmInviteLink',
  'revokeGtmInviteLink',
  'sendMobileWelcomeEmail',
  'sendTeamDomainNotice',
  'sessionCreation',
  'sessionLogin',
  'setGithubPullRequestAutoMerge',
  'setGithubPullRequestDraft',
  'setGithubPullRequestState',
  'setSystemStatus',
  'ssoLogin',
  'startCodexLogin',
  'toggleTeamAutoJoinDomain',
  'toggleTeamNonAdminInvites',
  'updateAiBillingAutoReload',
  'updateAiBillingOverage',
  'verifyEmailLink',
  'verifyFusionauthUserEmail',
  'verifyMergeRequest',
];

export const authBacklog = [
  'createTeamAgent', // Inviting an agent teammate gets it a computer; an admin app flow for now.
  'deleteTeamAgent', // Removing an agent teammate releases its computer; an admin app flow for now.
  'listTeamAgents', // Agent teammates fit a team entity; wrap with the team namespace later.
  'getTeamAgentVoice', // An agent teammate's call voice is an admin app setting for now.
  'setTeamAgentVoice', // An agent teammate's call voice is an admin app setting for now.
  'getTeamAgentBrowserCountry', // An agent teammate's browser exit country is an admin app setting.
  'setTeamAgentBrowserCountry', // An agent teammate's browser exit country is an admin app setting.
  'updateTeamAgent', // Renaming or re-describing an agent teammate is an admin app flow in its sidebar for now.
  'getTeamAgentMailbox', // A team admin's read-only view of an agent teammate's mail, in the app's teammate sidebar.
  'listTeamAgentMail', // A team admin's read-only view of an agent teammate's mail, in the app's teammate sidebar.
  'getTeamAgentMailMessage', // A team admin's read-only view of an agent teammate's mail, in the app's teammate sidebar.
  'getTeamAgentCosts', // An agent teammate's costs, shown to team admins in the app's teammate sidebar.
  'completeTeamComputerSetup', // The guided computer setup is an app flow.
  'listTeamComputerUsage', // Computer usage graphs belong to the app.
  'getTeamComputerOffer', // The buy dialog's offer belongs to the app.
  'getTeamComputerRollout', // Whether the app shows computers is an app gate.
  'listTeamComputers', // Computer lifecycle controls belong to the app.
  'purchaseTeamComputer', // Getting a computer belongs to the app.
  'releaseTeamComputer', // Computer lifecycle controls belong to the app.
  'retryTeamComputer', // Computer provisioning recovery belongs to the app.
  'setTeamComputerPower', // Computer lifecycle controls belong to the app.
] as const satisfies readonly (keyof AuthSdk)[];

export const calendarExcluded = [
  // Health probe is infra, not SDK surface.
  'healthHandler',
  // Answering a request to join a channel-shared event is a web-app action.
  'respondToJoinRequest',
] as const satisfies readonly (keyof CalendarSdk)[];

export const calendarBacklog =
  [] as const satisfies readonly (keyof CalendarSdk)[];

export const cognitionExcluded = [
  // Connection management (consent, sign-in and its callbacks) is the web
  // app's; agents connect through the harness's connected-apps routes.
  'addConnectorServer',
  'browseConnectorCatalog',
  'completeConnectorConnect',
  'finishConnectorCallback',
  'connectorOauthCallback',
  'connectorOauthClientMetadata',
  'forgetPreviousApps',
  'listConnectors',
  'listPreviousApps',
  'removeConnector',
  'startConnectorConnect',
  'updateConnector',
  // The same, for an agent teammate's connections, by its owner.
  'addManagedConnectorServer',
  'completeManagedConnectorConnect',
  'listManagedConnectors',
  'removeManagedConnector',
  'startManagedConnectorConnect',
  'updateManagedConnector',
  'callTool',
  'getBatchPreview',
  'getChatHistoryBatchMessagesHandler',
  'getChatsForAttachmentHandler',
  'getCitationHandler',
  'getMemoryHandler',
  'healthHandler',
  'rejectToolCall',
  // Channel discovery shares the app-only import workflow below.
  'discoverHandler',
  'runImportHandler',
  // Workspace reports and cancel routes back the in-chat import review card.
  'notionReportHandler',
  'cancelNotionHandler',
  'cancelWorkspaceHandler',
  'workspaceReportHandler',
  'getStateHandler',
  'getStateHandler2',
  'completeHandler',
  // Sidebar setup and import cards remember dismissals per user (web app only).
  'dismissedPromptsHandler',
  'dismissPromptHandler',
  // Proposes SQL for the web app's in-browser engine to execute.
  'generateDatabaseQuery',
  'setPricingHandler',
  // Display-only message translation belongs to the web reader.
  'translateMessage',
  'updateToolCall',
  'updateToolResponse',
] as const satisfies readonly (keyof CognitionSdk)[];

export const cognitionBacklog =
  [] as const satisfies readonly (keyof CognitionSdk)[];

export const connectionExcluded = [
  'batchSendMessageHandler',
  'broadcastMessageHandler',
  'getEntityHandler',
  'sendMessageHandler',
] as const satisfies readonly (keyof ConnectionSdk)[];

export const connectionBacklog =
  [] as const satisfies readonly (keyof ConnectionSdk)[];

export const contactsExcluded = [
  'addContact',
  'getContacts',
] as const satisfies readonly (keyof ContactsSdk)[];

export const contactsBacklog =
  [] as const satisfies readonly (keyof ContactsSdk)[];

export const emailExcluded = [
  'cancelBackfillGmail',
  'deleteLink',
  'disableLinkCalendar',
  'disableSync',
  // Draft reply is a Mail button and its settings: an agent writes its own
  // reply drafts with the draft methods it already has.
  'draftReply',
  'draftReplyOrigins',
  'getBackfillGmail',
  'getBackfillGmailActive',
  'getDraftReplySettings',
  'getMessagesBatch',
  'getReadReceiptPixel',
  'healthCheckLinks',
  'healthHandler',
  // Interactive account enrollment accepts passwords only in Macro's connection dialog.
  'imapConnect',
  // Mail server setup and folder routing belong to the owner's mailbox settings UI.
  'getImapMailboxSettings',
  'updateImapMailboxSettings',
  'imapDiscover',
  'imapSuggestion',
  'initUser',
  'listBackfillGmail',
  'patchSettings',
  'putDraftReplySettings',
  // Records a visible open only from a person's own session; programs cannot name readers.
  'recordMessageReadReceipt',
  // Mail asks for this as labels are looked at; changed labels reach SDK
  // readers through the label list they already read.
  'refreshLabels',
  'resyncLink',
] as const satisfies readonly (keyof EmailSdk)[];

export const emailBacklog = [
  // Belongs on CalendarEvent beside inviteGuests; the first release keeps
  // forwarding to the app's own surfaces, since the SDK also reaches agents.
  'forwardCalendarEvent',
] as const satisfies readonly (keyof EmailSdk)[];

export const notificationExcluded = [
  'bulkGetTypedNotificationsByEventItemIds',
  'getTypedNotificationsByEventItemId',
  'getUnsubscribes',
  'healthHandler',
  // Chat sidebar sections remain app-only navigation, like their storage
  // endpoints; so do their notification settings.
  'listSectionNotificationSettings',
  'removeUnsubscribeAll',
  'removeUnsubscribeItems',
  'unsubscribeAll',
  'unsubscribeEmail',
  'unsubscribeItems',
  'updateSectionNotificationSettings',
] as const satisfies readonly (keyof NotificationSdk)[];

export const notificationBacklog =
  [] as const satisfies readonly (keyof NotificationSdk)[];

export const propertiesExcluded = [
  // Task completion policy controls belong to the app's Settings page.
  'getTaskSettings',
  'mergeTag',
  'patchTaskSettings',
  'promoteTag',
] as const satisfies readonly (keyof PropertiesSdk)[];

export const propertiesBacklog =
  [] as const satisfies readonly (keyof PropertiesSdk)[];

export const scheduledActionExcluded = [
  'draftRoutine', // The routine editor's AI drafting; agents use CreateRoutine.
  'startRoutineDraftJob', // The routine editor's background drafting.
  'listRoutineDraftJobs', // The routine editor's background drafting.
  'getRoutineDraftJob', // The routine editor's background drafting.
  'discardRoutineDraftJob', // The routine editor's background drafting.
  'listScheduledActionCodeUpgrades', // The routine page's review of SDK upgrades.
  'listScheduledActionUnusableItems', // The routine page's knobs needing a new pick; a run fails the step with the same reason.
  'routineCatalog', // The new-routine flow's templates.
  'listRoutineSuggestions', // The app's suggestion surfaces; agents use CreateRoutine.
  'startSuggestionGeneration', // Onboarding starts the person's generation once the inbox connects.
  'recordSuggestionsSeen', // The app records each load; agents have no use for it.
  'getSuggestionGeneration', // The app polls it while fresh suggestions generate.
  'regenerateSuggestions', // The app's refresh button, at most hourly; generation sessions may not call it.
  'recordSuggestionsViewed', // The app records the person opening the feed; an agent's read is not a visit.
  'dismissRoutineSuggestion', // The app's suggestion surfaces.
  'scheduledActionHealth',
] as const satisfies readonly (keyof ScheduledActionSdk)[];

export const scheduledActionBacklog = [
  // Routine AI usage ships behind the app's routine-usage flag; wrap it on
  // the routine and its runs when that rolls out. The list form is the
  // routines page's batch read.
  'getScheduledActionRunUsage',
  'getScheduledActionUsage',
  'listScheduledActionsUsage',
] as const satisfies readonly (keyof ScheduledActionSdk)[];

export const searchExcluded = [
  'simpleUnifiedSearch',
  // Autocomplete suggestions for Mail search's from: and to: operators.
  'suggestEmailCorrespondents',
] as const satisfies readonly (keyof SearchSdk)[];

export const searchBacklog = [] as const satisfies readonly (keyof SearchSdk)[];

export const staticFilesExcluded = [
  'getFileDocumentation',
  'handleBulkDeleteFile',
  'handleDeleteFile',
  'handleGetMetadata',
] as const satisfies readonly (keyof StaticFilesSdk)[];

export const staticFilesBacklog =
  [] as const satisfies readonly (keyof StaticFilesSdk)[];

export const storageExcluded = [
  // Agent permission settings are the person's: the web app edits them, and
  // agents reach their own permissions only through the code-mode gate.
  'chooseAgentPermissionPolicy',
  'editAgentPermissionEntries',
  'getAgentPermissionCatalog',
  'getAgentPermissionPolicy',
  // A person's account manager history answers only their own session: the
  // web app's Settings page reads it, never a program.
  'listAccountManagerActivity',
  'listAccountManagerHistory',
  // A team admin's account-manager setting (who is managed, on or off) is
  // changed in the app's team settings, never by a program or a manager key.
  'getTeamAccountManagers',
  'setTeamAccountManagers',
  // The web frame's content token: a page URL for one viewer, renewed every
  // few minutes. Programs read an artifact's files with `files()` instead.
  'viewArtifact',
  // Superseded in the SDK by createCrmPipelineWithFields, which also takes
  // stages and fields.
  'createCrmPipeline',
  // Chat sidebar section editing and discovery remain app-only navigation.
  'createChannelSection',
  'deleteChannelSection',
  'listChannelSections',
  'previewChannelSection',
  'setChannelSection',
  'updateChannelSection',
  // Opening a host to a team takes its owner's own session: an agent can ask for
  // access but never grant it.
  'setHarnessTeamAccess',
  // Changing what an account manager's grant reaches takes the managed
  // person's own signed-in session; API keys and programs are refused.
  'setAccountManagerScopes',
  // Renewing an account manager's access takes the managed person's own
  // session: an API key, a Macro API token or a manager's key is refused.
  'renewAccountManagerGrant',
  // Asking to join a channel-shared event, and its sharer's request list,
  // are web-app actions.
  'listJoinRequests',
  'requestToJoin',
  // Browser Loro-session initialization/publication; SDK layout writes use putFormLayout.
  'collaborateForm',
  // The company Team tab's paging; SDK callers read a company's whole contact
  // list with listCompanyContacts.
  'listCompanyContactsPage',
  // The person-merge picker's list of people who share an address; SDK
  // callers find them with crm.searchContacts, which lists each person.
  'listContactsSharingAddresses',
  // Whether a person's calls are recorded is their own app setting; programs
  // are refused, so it has no SDK surface.
  'getCallRecordingSettings',
  'setCallRecordingSettings',
  // Stopping and resuming a call's recording is its owner's decision, made in
  // the call; programs are refused, so neither has SDK surface.
  'stopCallRecording',
  'resumeCallRecording',
  // Slack archive imports are browser-admin workflows, not SDK surface in v1.
  'cancelSlackImport',
  'completeSlackImportUploads',
  'createSlackImport',
  'finalizeSlackImport',
  'getSlackImport',
  'listSlackImports',
  'registerSlackImportUploads',
  // Low-level unified Office CRDT runtime & document-scoped media endpoints used by
  // the web/desktop Office editors; SDK callers use high-level document read/edit methods.
  'applyOfficeEdit',
  'bulkWakeupSyncServiceDocuments',
  'callWebhook',
  'createChannelScopedBot',
  'createCollabSurfaceToken',
  'createInstructionsHandler',
  'createViewHandler',
  'declineRing',
  'deleteCollabSurface',
  'ensureCollabSurface',
  // First-run sample content is provisioned by the app's feature-gated onboarding.
  'ensureStarterHandler',
  'deleteHistoryHandler',
  'deleteUserDocumentViewLocation',
  'deleteViewHandler',
  // Called by third parties holding a webhook's URL; its token, not the
  // SDK's credentials, authenticates it.
  'deliverDatabaseWebhook',
  // Old numeric comment links resolve inside the web app only.
  'entityMessageLegacy',
  'excludeDefaultViewHandler',
  'getAttachmentReferences',
  'getBatchChannelPreview',
  'getActiveCalls',
  'getBatchProjectPreview',
  'getBotOwnerProfiles',
  'getCollabSurface',
  // The web grid's incremental refresh after a version ping, not a user-facing surface.
  'getDatabaseTableChanges',
  'getDocumentListHandler',
  'getDocumentLocationV3',
  'getDocumentProcessingResult',
  'getDocumentViewsHandler',
  // Image bytes for the web app's `<img>` tags on a pull request page.
  'getGithubPullRequestImage',
  'getHistoryHandler',
  'getInstructionsHandler',
  'getItemsSoup',
  'getLocationHandler',
  // Authenticated document-scoped binary media proxy for the web/desktop Office viewers.
  'getOfficeAsset',
  // Raw unified Office CRDT projection payload for the web/desktop Office editors.
  'getOfficeProjection',
  // Legacy GET can start and ring a call; SDK starts use POST.
  'getOrCreateCall',
  // Suggestions for the web app's assignee picker.
  'getOutsideTeamPeople',
  'getPendingProjectsHandler',
  // The web app's access-checked thumbnails of AI slide renders; SDK renders
  // are the caller's static files, read by their id.
  'getPresentationRender',
  'getProjectsHandler',
  'getRingStatus',
  // Membership-scoped channel rows used by the email Share dialog.
  'getThreadChannelShares',
  // Status of the web app's own folder upload; uploads aren't an SDK surface.
  'getUploadExtractStatusHandler',
  'getUserDocumentViewLocation',
  'getViewsHandler',
  // Guest chat uses a live RTC session token, not SDK account credentials.
  'guestCallChatDeleteMessage',
  'guestCallChatPatchMessage',
  'guestCallChatPost',
  'guestCallChatPostMessage',
  'guestCallChatReactMessage',
  'guestCallChatRead',
  'guestCallChatReadThread',
  'healthHandler',
  'ingestTranscript',
  'initializeUserDocuments',
  'installSync',
  'jobProcessingResultHandler',
  'joinChannelByCode',
  // Legacy channel-scoped leave could leave a newer call; SDK leaves by call id.
  'leaveOrEndCall',
  // Live participant previews and browser session cleanup remain app flows.
  // Browser setup reserves an empty RTC room before creating a meeting.
  'meetingPrepare',
  'meetingCancelPreparation',
  'meetingGuestParticipants',
  'meetingLeave',
  'meetingParticipants',
  'mentionPreviews',
  // Idempotent lazy upgrade of a legacy v0 Office archive into a live sync room on editor open.
  'openOfficeDocument',
  // An agent's approval request card: a person in the channel reads and
  // answers it with a normal session in the app. Agent SDK credentials cannot.
  'agentApprovalsApprove',
  'agentApprovalsDecline',
  'agentApprovalsState',
  // The v1 vault, and the human review of agent access requests, require a
  // normal human session and item access. Agent SDK credentials cannot access it.
  'passwordsActivity',
  'passwordsAgentAccessRequests',
  'passwordsAgentResolveRequest',
  'passwordsAgentRevoke',
  'passwordsAnswerCredentialRequest',
  'passwordsClearCredentialUse',
  'passwordsCopy',
  'passwordsCopyUsername',
  'passwordsCreate',
  'passwordsCreateFolder',
  'passwordsCredentialRequest',
  'passwordsDeclineCredentialRequest',
  'passwordsDetail',
  'passwordsFolders',
  'passwordsGrants',
  'passwordsHistory',
  'passwordsImportBatch',
  'passwordsList',
  'passwordsMatch',
  'passwordsMoveFolder',
  'passwordsPatch',
  'passwordsRemove',
  'passwordsRemoveFavorite',
  'passwordsRemoveFolder',
  'passwordsRemoveTotp',
  'passwordsRenameFolder',
  'passwordsReveal',
  'passwordsSetFavorite',
  'passwordsSetTotp',
  'passwordsShare',
  'passwordsTeams',
  'passwordsTotp',
  'passwordsUpdate',
  'passwordsUsername',
  'passwordsVaultReadiness',
  'patchViewHandler',
  'postItemsSoup',
  'postItemsSoupAstGrouped',
  // Names for a pipeline board's chips, a web-app batch preview; SDK pipeline
  // entries already carry each record's name and detail.
  'previewCrmPipelineRecords',
  // Chip titles for a page of CRM records, a web-app batch preview; the SDK
  // reads companies and contacts by handle.
  'previewCrmRecords',
  // Live presence between viewers of a database, internal to the web app.
  'shareDatabaseAwareness',
  // Composer dictation is an app-internal, user-only upload flow.
  'transcribeDictation',
  // The web app's Ctrl+Z over the viewer's own session edits; the SDK's
  // applyOps does not surface the journal changes an undo names.
  'undoDatabaseChange',
  'uploadExtractFolderHandler',
  'uploadFolderHandler',
  // Raw binary asset upload paired with live Office editor mutations.
  'uploadOfficeAsset',
  'upsertHistoryHandler',
  'upsertUserDocumentViewLocation',
  // WhatsApp pairing, passkey handoff, and rollout configuration belong to the app session.
  'whatsappCancelPairing',
  'whatsappConnect',
  'whatsappDisconnect',
  // History imports and phone-number lookups need the owner's own session:
  // each wakes their phone, and WhatsApp bans bulk checks.
  'whatsappImportHistory',
  'whatsappLookup',
  'whatsappPairing',
  'whatsappPasskey',
  'whatsappStartLookup',
] as const satisfies readonly (keyof StorageSdk)[];

export const storageBacklog =
  [] as const satisfies readonly (keyof StorageSdk)[];

export const unfurlExcluded = [
  'proxyRequestHandler',
] as const satisfies readonly (keyof UnfurlSdk)[];

export const unfurlBacklog = [] as const satisfies readonly (keyof UnfurlSdk)[];
