/** Display verbs for SDK operations. These are the wire values, shared with Rust. */
export type SdkVerb =
  | 'created'
  | 'copied'
  | 'generated'
  | 'uploaded'
  | 'imported'
  | 'edited'
  | 'renamed'
  | 'moved'
  | 'reordered'
  | 'archived'
  | 'deleted'
  | 'restored'
  | 'shared'
  | 'unshared'
  | 'invited'
  | 'added'
  | 'removed'
  | 'linked'
  | 'unlinked'
  | 'sent'
  | 'posted'
  | 'reacted'
  | 'submitted'
  | 'scheduled'
  | 'cancelled'
  | 'confirmed'
  | 'approved'
  | 'rejected'
  | 'enabled'
  | 'disabled'
  | 'ran'
  | 'stopped'
  | 'joined'
  | 'left'
  | 'blocked'
  | 'unblocked'
  | 'labeled'
  | 'marked'
  | 'requested'
  | 'registered'
  | 'read'
  | 'listed'
  | 'searched'
  | 'queried'
  | 'checked';

// Every key is a generated method called by handwritten SDK code. Keep this
// explicit: HTTP method alone cannot distinguish a POST read from a write.
const methods: Record<string, Partial<Record<SdkVerb, string>>> = {
  'agent-harness': {
    read: `
      getAgentAutoArchivePreferences getAgentCodingPreferences getAgentDefaults getAgentSandboxSize
      getAgentSession
      getAgentSessionAutoArchive getAgentSessionChanges getAgentSessionChangesPatch getCodeExecution
      getAgentSessionLog getAgentSessionFoldedLog getAgentSessionPermissions getSessionReview
      getAgentVoiceSample listTeammateEvents
    `,
    listed: `
      listAgentConversations listAgentRepositories listAgentRepositoryBranches
      agentSessionsForPullRequest getAgentSessionActivity listExecutionConnectedApps
      listConnectedAppTools listExecutionReviews listAgentSessionPullRequests getAgentSessionQueue
      listAgentSessionUpdates listCodingAgents getAgentVoices
    `,
    searched: 'discoverConnectedApps searchConnectedAppTools',
    created: 'createAgentSession createSessionReview',
    edited: `
      putAgentAutoArchivePreferences putAgentCodingPreferences putAgentDefaults putAgentSandboxSize
      chooseAgentMode
      putAgentSessionAutoArchive updateAgentSessionPermissions editQueuedAction
      putAgentSessionSandboxSize setAgentNextWake ackTeammateEvents
    `,
    renamed: 'renameAgentSession',
    archived: 'setAgentSessionArchived',
    deleted: 'deleteAgentSession',
    ran: `
      startFreshAgentConversation retryAgentConversationTurn refreshAgentSessionChanges
      callConnectedAppTool controlAgentSession steerQueuedAction
    `,
    linked: `
      linkAgentSessionPullRequest
      linkAgentSessionTask
    `,
    unlinked: 'unlinkAgentSessionPullRequest',
    added: 'addConnectedMcpServer',
    removed: 'removeQueuedAction',
    submitted: 'answerAgentSessionToolApproval',
    approved: 'decideSessionReview',
    requested: 'openInApp',
    shared: 'presentSessionView',
  },
  'scheduled-action': {
    generated: 'suggestRoutine',
    checked: 'checkScheduledAction',
    listed: 'listScheduledActions listScheduledActionHistory listSuggestions',
    read: 'getScheduledAction getScheduledActionTemplate reviewSuggestions reviewRoutineSuggestions',
    created:
      'createScheduledAction spawnSubRoutine addSuggestion nameSuggestionTopic',
    deleted: 'deleteScheduledAction',
    edited:
      'updateScheduledAction detachScheduledAction rewriteSuggestion setScheduledActionAppearance',
    enabled: 'setScheduledActionEnabled activateScheduledActionTemplate',
    ran: 'executeScheduledActionNow',
    stopped: 'stopScheduledActionRun',
    unshared: 'unshareScheduledActionTemplate',
    shared: 'shareScheduledActionTemplate',
    archived: 'retireSuggestion retireRoutineSuggestion',
    linked: 'attachSuggestionDraft',
    submitted: 'reportSuggestionRun',
    approved: 'acceptSuggestion',
    rejected: 'dismissSuggestion',
    restored: 'restoreSuggestion',
    cancelled: 'stopSuggestionRun',
  },
  unfurl: { read: 'getUnfurl getUnfurlBulk' },
  auth: {
    read: 'macroApiToken getReferralCode getTeam getUserInfo postProfilePictures getOwnTeamAgentCosts getTeamAgentOwnerTimeZone',
    listed:
      'emailConnectionProviders getTeamInvites getUserTeams getUserNamesWithEmail',
    sent: 'sendReferralCode',
    invited: 'inviteToTeam',
    deleted: 'deleteTeamInviteHandler',
    edited: 'putUserName putProfilePictureFile patchTeam updateOwnTeamAgent',
    uploaded: 'createProfilePictureUpload',
  },
  calendar: {
    listed:
      'getAvailabilityCalendars listCalendars listBookings listBookingRescheduleSlots listBookingLinks',
    read: `
      calendarEventProviderUrl calendarReplacementStatus getManagedBooking getBookingInsights
      getBookingSettings getTeamSharing getTimeZone
    `,
    checked: 'prepareCalendarReplacement',
    created: 'createCalendarEvent createBookingLink',
    copied: 'copyCalendarEvent',
    deleted: 'deleteCalendarEvent',
    edited: `
      setAvailabilityCalendar updateCalendarEvent changeBooking editBookingLink saveBookingSettings
      setCalendarColor setTeamSharing setTimeZone
    `,
    invited: 'inviteCalendarEventGuests',
    confirmed: 'rsvpCalendarEvent confirmCalendarReplacement',
    cancelled: 'discardCalendarReplacement',
  },
  cognition: {
    listed: 'listSkills listImportEntities listAiUsageLedger',
    added: 'trackImportEntity',
    rejected: 'declineImportEntity',
    imported: 'importNotionPage',
    read: `
      getUsageHandler getChatHistoryHandler getChat fetchWebPage
      getChatPermissions getUserActivity readExplicitMemory readMyActivity readSkill
    `,
    searched: 'searchWeb',
    queried: 'decisions decisionsBatch structuredCompletion',
    created: 'createConfirmedCalendarEvent createChat',
    deleted: 'deleteChat permanentlyDeleteChat',
    edited: `
      patchChat
      editExplicitMemory
    `,
    copied: 'copyChat',
    restored: 'revertDeleteChat',
    sent: 'sendConfirmedEmail sendChatMessage',
    generated: 'generateImage',
    stopped: 'stopChatStream',
  },
  'static-files': { uploaded: 'putPresignedUrl' },
  contacts: { searched: 'searchPeople', listed: 'listContactListMembers' },
  email: {
    read: `
      getAttachment getAttachmentDocumentId messageOperationStatus resolveMessageOperation
      getMessage getMessageEml mailboxSettingsOperations getThread getThreadCalendarInvitations
      getThreadReadReceipts getMessageReadReceiptEvents getAgentMailbox readAgentMailboxMessage getAgentMailboxSendCaps getAgentMailSnapshot
    `,
    listed: `
      listAgentMailboxMessages listAgentMailboxArrivals listContacts listBlockedSenders getScheduledMessages listEmailFilters listLabels listLinks
      previewsInboxCursor getThreadMessagesHandler getRecentReadReceipts
    `,
    blocked: 'blockSender',
    unblocked: 'unblockSender',
    restored: 'recoverDraftTransfer',
    created: 'createDraft createLabel createAgentMailSnapshot',
    renamed: 'renameLabel',
    scheduled: 'upsertScheduledMessage',
    deleted: 'deleteScheduledDraft deleteDraft deleteEmailFilter deleteLabel',
    added: 'addDraftAttachment addForwardedAttachment',
    removed: 'removeDraftAttachment removeForwardedAttachment',
    uploaded: 'completeDraftAttachment',
    moved: 'transferDraft',
    edited: 'upsertEmailFilter updateThreadState updateThreadProject',
    sent: 'sendMessage sendAgentMailboxMessage replyAgentMailboxMessage',
    labeled: 'addRemoveLabel addRemoveThreadLabel',
    archived: 'archiveThreads archiveThread',
    ran: 'threadOperations',
    marked: 'threadSeen',
    copied: 'copyThreadCalendarInvitation',
    cancelled: 'cancelAgentMailboxQueuedSend',
    registered: 'expectAgentMailboxMail',
  },
  notification: {
    removed: 'removeUnsubscribeItem resetChannelNotificationSettings',
    listed: `
      listAgentSessionNotificationSettings
      listChannelNotificationSettings
      listTypedNotifications
      getNotificationTypePreferences
    `,
    read: 'getTypedNotificationById',
    deleted: 'bulkDeleteUserNotificationsV2 deleteUserNotificationV2',
    marked:
      'bulkMarkNotificationsDone bulkMarkNotificationsSeen bulkMarkNotificationsUndone',
    disabled: `
      disableNotificationType
      unsubscribeItem
    `,
    enabled: 'enableNotificationType',
    edited: `
      updateAgentSessionNotificationSettings
      updateChannelNotificationSettings
    `,
    sent: 'sendPing',
  },
  properties: {
    labeled: 'ensureTagSet',
    listed: 'listProperties getPropertyOptions listTags',
    read: 'getPropertyDefinition getBulkEntityProperties getEntityProperties',
    created: 'createPropertyDefinition',
    deleted:
      'deletePropertyDefinition deletePropertyOption deleteEntityProperty',
    added: 'addPropertyOption addEntityPropertyOption createStatusOption',
    removed: 'removeEntityPropertyOption',
    reordered: 'reorderStatusOptions',
    archived: 'archiveStatusOption',
    edited: `
      updatePropertyOption updateStatusOption bulkUpdateEntityPropertyOptions setEntityProperty
      bulkUpdateEntitiesPropertyOptions
    `,
  },
  search: { searched: 'unifiedSearch' },
  storage: {
    generated: 'renderCanvas renderPresentation',
    rejected: 'declineCall',
    read: `
      getAccountManagerGrant getAccountManagerPair getAgentAccountManagement getDocumentAnchors getSelfBot getBot meetingLookup
      meetingInvitePermissions getCallRecord getCallSharePermissions previewSmartTag getActivity getChannel
      getMyChannelAccessRequest getChannelAccessRequest getContactByEmail getContact getCrmContactPhones getCompany getCompanyByDomain
      getCrmCompanyVisibility getCrmContactVisibility
      getCrmPipeline getCrmPipelinePermissions getCrmPipelineStageRequirements getCrmPipelineTable
      getCrmEmailPolicy getCrmEmailPrivacy getCrmEmailRulePreview getCrmEmailRuleRevision
      getCrmMemberAccess getCrmTeamSettings getCrmTeamStages getDatabase getDatabasePermissions getDatabaseRowHistory
      getDatabaseViewPositions getDocumentByTeamSlug getDocumentPermissionsToken
      getBatchPreviewHandler getDocument getDocumentBranchName getDocumentGithubPullRequests
      getDocumentShortId getSkillDescription getDocumentTeamShare getDocumentTextContent
      getDocumentVersion accessRequestsState getEntityPermission externalChat externalChatDelivery
      externalChatMessage externalChatPermissions getForeignEntityBySource getForeignEntity getForm
      getFormPermissions getMyFormResponse getFormResponseSummary getFormTally getGithubPullRequest
      getGithubPullRequestChanges getGithubPullRequestChangesPatch getHarnessPairing getSelfHarness
      getInitiative entityMessageGetMessage entityMessageGetThread getProjectHandler
      getProjectUserAccessLevel getProjectPermissionsV2 getEmailFollowup getDocumentPermissionsV2
      getWebhook whatsappAccount eventIcs getChannelJoinLink getCrmPipelineViewPositions
      exportDocument streamEvents streamEventsAlias
      passwordsAgentDisclose passwordsAgentFetchCredential passwordsAgentMyRequest passwordsAgentTotpCode
      passwordsAgentCredentialRequest agentApprovalsAgentGet
      exportCrmPipelineCsv getBatchCallRecordPreview getCallRecording getCrmPipelineCsv getDatabaseQuery getDocumentMarkdown getInitiativeActivity getInitiativeDescription getSavedViewDefinition readCanvasScene readDesign readIllustratorDocument readPhotoshopDocument readPresentation readSpreadsheet readWordDocument
      getTaskTemplate getProjectTemplate captureProjectTemplate getTimer getTimeSummary exportTime getCrmTrashRemoval
      getPlannedSession
      getArtifact getArtifactVersion getArtifactVersionFiles
    `,
    listed: `
      eventCatalog listAccountManagers listAgents listBots listBotChannels listBotTokens listOccurrences
      listTeamCalendar listTeamOutOfOffice meetingList meetingListActive listChannelLabels
      getChannelAttachments listChannelBots getChannelParticipants getChannels listCrmBlockedDomains
      listCrmEmailCorrespondents listCrmEmailPolicyHistory listCrmExcludedEmailThreads
      listCompanyContacts listCrmPipelines listTrashedCrmPipelines listCrmPipelineDetails getCrmPipelineRows listDatabases listDatabaseColumnCasts
      listDatabaseWebhooks getUserDocumentsHandler getSystemSkillsHandler externalChats
      externalChatMessages externalChatMessageAttachments listFavorites listForms
      listAccessibleForms getGithubPullRequestFacets getGithubPullRequestTasks listHarnesses
      listHarnessAgents listHarnessSessions listInitiatives messageTimeline messageTimelineEntries
      getPinsHandler getProjectContentHandler recentlyDeleted listEmailReminders listUserApiKeys
      listWebhooks whatsappChats
      getCallParticipants getLiveCalls listCrmRecordPipelineEntries listHarnessDirectory listHarnessResidents listSavedViewDefinitions pageInitiatives
      listTaskTemplates listProjectTemplates listTimeEntries listCrmSharedMailboxes listCrmTrash
      listPlannedSessions listTaskPlannedSessions
      listArtifactVersions
    `,
    searched: `
      searchContacts taskSimilaritySearchHandler passwordsAgentSearch
      findCrmPipelineEntries searchCrmPipelineEntries
    `,
    queried: `
      previewCrmEmailRules validateCrmEmailRules previewCrmMerge
      previewCrmMailboxRemoval previewCrmRecordDeletion
      queryCrmPipelineRows queryDatabases readDatabases postItemsSoupAst
      calculateSpreadsheet
    `,
    checked: `
      inferDatabaseColumnType validateWebhook validateDocumentPermissionsToken
      checkActiveCall getCallRingState getTeamAvailability
    `,
    requested:
      'requestAccountManager requestChannelAccess accessRequestsSubmit passwordsAgentRequestAccess passwordsAgentRequestCredential agentApprovalsAgentRequest',
    created: `
      getOrCreateDm getOrCreatePrivate createAgent createAnchor createBot createBotToken
      createChannelLabel meetingCreate createChannel createCrmCompany createCrmContact
      createCrmTeamContact createCrmPipelineWithFields createDatabase createDatabaseWebhook createDocument
      createCanvasHandler createMarkdownHandler createSkillHandler createSnippetHandler
      createTaskHandler externalChatAdd createForm createHarnessPairing createInitiative
      entityMessageCreate createProjectHandler createUserApiKey createWebhook
      createSavedViewDefinition createSpreadsheet createPresentation saveDatabaseQuery startCall
      createTaskTemplate createProjectTemplate applyProjectTemplate passwordsAgentCreate
      createArtifact publishArtifactVersion
    `,
    edited: `
      passwordsAgentUpdate passwordsAgentSetTotp setAgentAccountManagement
      updateCrmEmailPolicy updateCrmEmailPrivacy
      resetCrmTeamStages updateAgent editAnchor patchBot meetingUpdate editCallRecord
      editCallTranscript patchChannel setChannelPicture setEmailSync setCompanyHidden
      setCrmCompanyName setCrmCompanyLogo setContactHidden setCrmContactName setCrmContactLinkedin
      removeCrmContactLinkedin setCrmContactRole removeCrmContactRole setCrmContactPhones applyCrmPipelineOps
      setCrmCompanyVisibility setCrmContactVisibility
      updateCrmPipelinePermissions setCrmPipelineStageRequirement putCrmTeamSettings
      putCrmTeamStages applyDatabaseOps updateDatabasePermissions convertDatabaseColumn
      presaveDocumentHandler editDocument saveDocumentHandler editDocumentWithAi simpleSave
      setSkillDescription setDocumentTeamShare accessRequestsSetDirect externalChatUpdatePermissions
      updateForm putFormLayout updateFormPermissions editMyFormResponse patchHarness
      updateInitiative entityMessageEdit entityMessagePatchThread editThreadV2 editProjectV2
      patchWebhook
      setDatabaseAppearance setDocumentAppearance setFormAppearance setInitiativeAppearance
      applyCanvasEdits editCanvasWithAi editCrmPipeline editPresentation editSpreadsheet editSpreadsheetWithAi editWordDocument patchAgent addCrmContactEmail removeCrmContactEmail setCrmContactEmail addCrmCompanyDomain removeCrmCompanyDomain updateCrmPipelineEntries updateSavedViewDefinition setSavedViewAppearance writeDocumentMarkdown
      updateTaskTemplate updateProjectTemplate updateTimeEntry commitCrmMerge
    `,
    renamed: 'renameChannelLabel renameCrmPipeline',
    deleted: `
      cancelCrmEmailRulePreview
      deleteAnchor deleteBot revokeBotToken deleteCallRecord deleteChannelLabel deleteEntityMention
      deleteChannel permanentlyDeleteDocument deleteDocument accessRequestsRemoveDirect
      externalChatRemove deleteDatabaseWebhook deleteSelfHarness deleteHarness deleteInitiative
      entityMessageDeleteMessage entityMessageDeleteThread deleteProjectHandler
      permanentlyDeleteProject deleteUserApiKey deleteWebhook
      deleteSavedViewDefinition
      deleteTaskTemplate deleteProjectTemplate deleteTimeEntry deletePlannedSession
      deleteCrmRecords
    `,
    removed: `
      removeBotFromChannelByBot removeParticipants removeFavoriteByEntity removePinHandler
      removeCrmPipelineEntries removeCrmMailboxRecords
    `,
    added: `
      addChannelBot addParticipants addFavorite addPinHandler
      addCrmPipelineEntries logTime logPlannedSession
    `,
    blocked: 'blockCrmDomain',
    unblocked: 'unblockCrmDomain',
    copied: `
      copyDocument duplicateDatabase
      copyPresentation
    `,
    imported: `
      importDatabaseTable
      importCrmCompaniesCsv importCrmPipelineCsv
    `,
    uploaded: 'uploadFile externalChatUpload',
    archived: 'trashCrmPipeline',
    restored:
      'revertDeleteDocument revertDeleteProject restoreCrmTrashRecords restoreArtifactVersion',
    shared: `
      meetingShare toggleShareWithTeam shareCrmPipeline accessRequestsDirect
      shareWithChannel
    `,
    unshared: 'revokeAccountManagerGrant',
    invited: 'meetingInvite meetingInviteUsers',
    cancelled:
      'meetingCancel cancelChannelAccessRequest accessRequestsCancel discardTimer',
    joined: `
      joinChannel
      joinCall meetingGuestJoin meetingJoin
    `,
    left: `
      leaveChannel
      leaveCall
    `,
    confirmed: `
      respondToAccountManagerRequest acceptAccountManagerGrant resolveChannelAccessRequest accessRequestsResolve
      approveHarnessPairing claimHarnessPairing agentApprovalsAgentUse
    `,
    submitted: 'submitFormResponse',
    sent: 'postChannelBotWebhook externalChatSend externalChatSends',
    posted: `
      postActivity entityMessageTyping
      commentOnDocumentText
    `,
    reacted: 'entityMessageReact',
    linked: `
      createEntityMention
      setCrmContactCompany
    `,
    unlinked: 'unlinkCrmContactCompany',
    reordered: `
      reorderFavorites reorderPinsHandler
      reorderSavedViewDefinitions
    `,
    labeled: 'setChannelLabel',
    marked: 'setEmailFollowup externalChatRead',
    ran: 'startTimer',
    stopped: 'stopTimer',
    scheduled: 'planTime',
    moved: 'updatePlannedSession',
  },
};

export const sdkVerbs: Record<string, SdkVerb> = {};
for (const [service, byVerb] of Object.entries(methods)) {
  for (const [verb, names] of Object.entries(byVerb)) {
    for (const name of names.trim().split(/\s+/)) {
      const key = `${service}.${name}`;
      if (sdkVerbs[key]) throw new Error(`duplicate SDK verb for ${key}`);
      sdkVerbs[key] = verb as SdkVerb;
    }
  }
}
