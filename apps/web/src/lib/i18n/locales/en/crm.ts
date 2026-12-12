export default {
  accessDenied: "You don't have access to CRM",
  accessDeniedHelp: 'Ask a team admin or owner to restore your access.',
  accessCheckFailed: "Couldn't check your CRM access.",
  listLoadFailed: "Couldn't load this list.",
  listReloadHelp: 'Please try again to reload this view.',
  tryAgain: 'Try again',
  memberAccessAlways: 'Owners and admins always have CRM access.',
  memberAccessFor: 'CRM access for {{name}}',
  memberAccess: 'CRM access',
  memberAccessOff: 'No CRM access',
  memberAccessFixed: 'Always has CRM access',
  memberAccessTitle: 'Who can use CRM',
  memberAccessLoadFailed: "Couldn't load who can use CRM.",
  memberAccessDescription:
    "People without CRM access don't see Customers or CRM records. They keep their own email contribution settings.",
  policyChange: 'Change',
  policyRules: 'Sharing rules',
  policyEdit: 'Edit JSON',
  policySetup: 'Set up rules',
  policyChoices: 'Use threads, people, addresses, domains or companies.',
  policySelected: 'Primary mailbox · Selected by rules',
  policyAll: 'Primary mailbox · All eligible mail',
  policyOff: 'Primary mailbox · Sharing off',
  policySelectedMailbox: 'Selected by rules',
  policyAllMailbox: 'All eligible mail',
  policyOffMailbox: 'Sharing off',
  policyStopping: 'Primary mailbox · Stopping sharing…',
  policyRuleDescription:
    'A thread is included if any rule matches. Private threads and blocked domains take priority.',
  policyDomain: 'Domain',
  policyAddress: 'Address',
  policyContact: 'Person',
  policyCompany: 'Company',
  policyThread: 'Thread',
  policyDomainDescription: 'This domain and its subdomains',
  policyContactDescription: 'All addresses currently on this contact',
  policyCompanyDescription:
    'Current company domains only. Add people with contact rules.',
  policyThreadDescription: 'This thread in your primary mailbox',
  policyThreadMailboxDescription: 'This thread in {{mailbox}}',
  policyUnavailableRecord:
    'Record name unavailable. The saved rule is retained.',
  policyEmpty: 'No rules. An empty rule list selects no email.',
  policyHistory: 'History',
  policyPreview: 'Preview counts',
  policyRecordsRemain:
    'Changing or stopping sharing hides your ineligible email copies. When you stop, you can remove the companies and people only your mailbox added; everything else stays. A teammate’s eligible copy may still be visible.',
  policyRecordsRemainShared:
    'Stopping hides this inbox’s email copies. You can remove the companies and people only this inbox added; everything else stays. A teammate’s eligible copy may still be visible.',
  policyEffect:
    'A matching person or domain shares the whole thread, including past and future messages. Person and company rules follow their current addresses and domains. Your exclusions always apply.',
  policyEditorTitle: 'Edit sharing rules',
  policyEditorDescription:
    'Replace your sharing rules with JSON. Your agent can also manage these for you.',
  policyEditorMailboxDescription:
    'Replace sharing rules for {{mailbox}} with JSON. Your agent can also manage these for you.',
  policyDefinition: 'Rule definition',
  policyFormatHelp:
    'Use thread, address, contact, domain and company rules with a kind field. Person, company and thread rules use their record IDs.',
  policyJsonLabel: 'Sharing rules JSON',
  policyFormat: 'Rule format',
  policyRewrite: 'Rewrite',
  policyRewriteHint: 'Ask Macro to rewrite these rules',
  policyRewriteInstruction: 'How should Macro change the rules?',
  policyRewriting: 'Rewriting rules…',
  policyRewriteFailed: 'Failed to rewrite the rules',
  policyRewriteNoPerson: 'No person in CRM matches “{{value}}”.',
  policyRewriteNoCompany: 'No company in CRM matches “{{value}}”.',
  policyRewriteNoThread: 'No thread in this mailbox matches “{{value}}”.',
  policyRewriteManyPeople:
    'More than one person matches “{{value}}”. Use their email address.',
  policyRewriteManyCompanies:
    'More than one company matches “{{value}}”. Use its domain.',
  policyRewriteManyThreads:
    'More than one thread matches “{{value}}”. Add words from its subject.',
  policyRewriteTooMany: {
    other: 'Name at most {{count}} people, companies or threads at a time.',
  },
  policyRewriteTooManyPeople: {
    other:
      'Name at most {{count}} people at a time, or use their email addresses.',
  },
  policyRewriteUnchanged: 'The rules already do that.',
  policyWhenSaved: 'When you save',
  policySaveEffect:
    'Saving validates and replaces the active rules and starts sharing matching email. A preview is optional.',
  policySave: 'Save and share',
  policySaving: 'Validating and saving…',
  policySaved: 'Rules saved. Matching email is now shared.',
  policyInvalidJson:
    'Check the JSON. Use schema_version: 1 and an include list of rules with a kind field.',
  policyRuleNeedsKind: 'Rule {{index}} needs a kind field.',
  policyCanonicalized:
    'Rules were normalized, sorted and deduplicated. The saved definition is shown in the editor.',
  policyBroadWarning:
    'Rule {{index}} may select most of your email because it matches your address or domain.',
  policyInactiveWarning:
    'Rule {{index}} currently has no active targets. The saved rule is retained.',
  policyConflictTitle: 'Sharing changed since you opened this',
  policyConflictDescription:
    'Your edits are kept. Review the current rules before deciding to save again.',
  policyInspect: 'View current rules',
  policyReviewTitle: 'Current sharing rules',
  policyReviewDescription:
    'Compare these current rules with your draft. Reviewing them does not save or share anything.',
  policyUseReviewed: 'I reviewed these rules — return to my draft',
  policyDraft: 'Your draft',
  policyGateOff:
    'Rule editing and count previews are currently unavailable. You can still inspect your rules and history or stop sharing.',
  policyPreviewTitle: 'Preview sharing',
  policyPreviewDescription:
    'Counts for your primary mailbox only. No email content is shown.',
  policyPreviewMailboxDescription:
    'Counts for {{mailbox}} only. No email content is shown.',
  policyPreviewReady: 'Ready to preview',
  policyPreviewComplete: 'Preview complete',
  policyPreviewPartial: 'Partial preview',
  policyPreviewRunning: 'Preview in progress',
  policyPreviewCancelled: 'Preview cancelled',
  policyPreviewStale: 'Preview is out of date',
  policyPreviewStaleDescription:
    'Your draft, sharing or live records changed, or this preview belongs to an earlier decision. Run a preview for this draft to see current counts.',
  policyPreviewLowerBounds: 'These counts are lower bounds, not totals.',
  policyPreviewScanned: {
    one: '{{count}} thread checked',
    other: '{{count}} threads checked',
  },
  policyPreviewSnapshot: 'As of {{time}}',
  policyPreviewLive:
    'Live person and company rules can change after this snapshot. A teammate may still contribute their own copy.',
  policyPreviewRun: 'Run preview',
  policyPreviewAgain: 'Run preview again',
  policyPreviewReplace: 'Replace current preview',
  policyPreviewCancel: 'Cancel preview',
  policyPreviewRefresh: 'Refresh counts',
  policyAtLeast: { other: 'At least {{count}}' },
  policyCountCurrent: 'Currently shared',
  policyCountProposed: 'Would be shared',
  policyCountAdded: 'Newly shared',
  policyCountRemoved: 'Would stop sharing',
  policyCountRetained: 'Still shared',
  policyCountDenied: 'Kept private by exclusions',
  policyHistoryTitle: 'Sharing history',
  policyHistoryDescription:
    'Changes made by you, by agents acting for you, by merges, and by team admins who stopped your sharing.',
  policyHistoryMailboxDescription:
    'Changes made to {{mailbox}} by you, by agents, by merges, and by team admins.',
  policyHistoryRecent: 'Recent changes',
  policyHistoryEmpty: 'No changes yet.',
  policyHistoryOlder: 'Load older changes',
  policyHistoryReadOnly:
    'Opening a saved rule definition does not change what you share.',
  policyViewRules: 'View rules',
  policyActionRules: 'Sharing rules replaced',
  policyActionAll: 'All eligible email shared',
  policyActionWithdraw: 'Sharing stopped',
  policyActionRevoke: 'Mailbox access revoked',
  policyActionTargets: 'Live rule targets changed',
  policyActionMerged: 'Companies merged',
  policyActionPeopleMerged: 'People merged',
  policyActionStoppedByAdmin: 'Stopped by a team admin',
  emailSharingChangedBody:
    'Companies your sharing rules named were merged, so your rules were updated.',
  emailSharingChangedPeopleBody:
    'People your sharing rules named were merged, so your rules were updated.',
  emailSharingStoppedByAdminBody:
    'A team admin stopped sharing your email with CRM. You can share it again in CRM settings.',
  emailSharingStoppedByAdminTrashedBody:
    'A team admin stopped sharing your email with CRM and moved the {{records}} only your mailbox added to the Trash, where admins can restore them. You can share it again in CRM settings.',
  policyActionUnknown: 'Sharing changed',
  policyActorMember: 'You',
  policyActorAgent: 'Your agent',
  policyActorApi: 'Your authorized API session',
  policyActorSystem: 'System',
  policyActorUnknown: 'Attribution unavailable',
  policyAttribution: '{{actor}} · {{time}}',
  policyUpdated: 'Updated by {{actor}} · {{time}}',
  policyRevisionTitle: 'Saved sharing rules',
  policyRevisionUnavailable: 'This saved definition is unavailable.',
  policyRevisionDescription:
    'This is the saved definition. Person and company targets resolve live; this is not a historical list of included email.',
  policyFormatTitle: 'Five selector types',
  policyFormatDescription:
    'Use schema_version: 1 and an include array. An empty array selects nothing. Rules use any-match logic; exclusions always win.',
  policyModeTitle: 'Change email sharing',
  policyModeDescription: 'Choose what your primary mailbox contributes.',
  policyModeMailboxDescription: 'Choose what {{mailbox}} contributes.',
  policyModeCurrent: 'Current',
  policyModeSelected: 'Selected by rules',
  policyModeAll: 'All eligible email',
  policyModeAllDescription:
    'Share all past and future mail, subject to your exclusions.',
  policyReviewAll: 'Share all eligible email',
  policyReviewAllDescription:
    'All eligible past and future email from {{mailbox}} will be shared with your team. Blocked domains, personal-email settings and excluded threads still apply.',
  policySharingOptions: 'Sharing options',
  policyStoppedTitle: 'Email sharing stopped',
  policyStoppedDescription:
    'Your mailbox no longer contributes email to this team.',
  policyStoppedMailboxDescription:
    '{{mailbox}} no longer contributes email to this team.',
  policyInboxConnected:
    'Your inbox stays connected. You can choose to share again later.',
  policySharedInboxConnected:
    'The inbox stays connected. You can share it again later.',
  policyBack: 'Back to CRM',
  policySettingsDescription:
    'Manage email sharing and shape your team’s deal pipeline.',
  privacyExcludeThread: 'Exclude thread from CRM',
  privacyThreadExcluded:
    'Your thread is excluded from CRM. Manage it in Email settings; a teammate’s copy may still be shared.',
  privacyThreadsTitle: 'Excluded threads',
  privacyThreadsDescription:
    'Only your copy is hidden. To add one, choose “Exclude thread from CRM” in the thread’s menu.',
  privacyNoThreads: 'No excluded threads.',
  privacyThreadNoSubject: '(No subject)',
  privacyRestoreThread: 'Remove',
  privacyRestoreThreadLabel: 'Remove {{subject}} from excluded threads',
  privacyIncludeThread: 'Remove from excluded threads',
  privacyThreadNotOwned: 'This thread is not in your mailbox.',
  privacyThreadNotShared: 'Your email isn’t shared with CRM.',
  privacyThreadOtherMailbox: 'This mailbox isn’t shared with CRM.',
  privacyThreadNoTeam: 'Join a team to share email with CRM.',
  privacyThreadLoading: 'Checking CRM email sharing…',
  privacyThreadLoadFailed: 'Could not check CRM email sharing. Try again.',
  privacyThreadSaving: 'Saving CRM email sharing…',
  privacyThreadsFirst: 'Back to first page',
  privacyThreadsNext: 'Next page',

  email: 'Email',
  addEmail: 'Add email',
  manageContactEmail: 'Email options for {{email}}',
  contactEmailLabel: 'Email: {{email}}',
  contactEmailSummary: {
    one: 'Email: {{email}} and {{count}} more',
    other: 'Email: {{email}} and {{count}} more',
  },
  makePrimaryContactEmail: 'Make primary',
  makeContactEmailPrimaryNamed: 'Make {{email}} primary',
  removeContactEmail: 'Remove',
  removeContactEmailNamed: 'Remove {{email}}',
  addEmailPlaceholder: 'Add an email address',
  savingContact: 'Saving…',
  cancel: 'Cancel',
  company: 'Company',
  loadingCompanies: 'Loading companies',
  companySearchFailed: 'Couldn’t search all companies.',
  retryContact: 'Retry',
  addCompany: 'Add company',
  editContactCompany: 'Change contact company',
  noCompany: 'No company',
  removeCompany: 'Remove company',
  removeCompanyTitle: 'Remove company from this contact?',
  removeCompanyBody:
    'The contact, its email history and its discussions are kept. It will no longer appear under this company.',
  contactCompanyLinkedByEmail:
    'Linked by an email address on this company’s domain.',
  searchCompanies: 'Search companies…',
  contactEditFailed: 'Could not save this change. Try again.',
  contactEmailConflict:
    'This email is already associated with another contact in this team.',
  contactEditConflict:
    'This change conflicts with an existing record or an archived company.',
  contactEditUnavailable:
    'This contact or company is no longer available to edit.',
  contactEditInvalid:
    'This change is unavailable. Check the value and try again.',
  phone: 'Phone',
  addPhone: 'Add phone',
  editPhone: 'Edit phone',
  removePhone: 'Remove phone',
  savePhone: 'Save',
  callPhone: 'Call {{number}}',
  phoneInvalid: 'Enter a valid phone number.',
  phoneTooShort: 'This number is too short.',
  phoneChanged: 'This number changed. Close this editor and try again.',
  phoneCountry: 'Country code',
  phoneCountryValue: 'Country code: {{country}} ({{code}})',
  searchCountries: 'Search countries or codes',
  noMatchingCountries: 'No countries matching "{{query}}"',
  linkedin: 'LinkedIn',
  addLinkedin: 'Add LinkedIn',
  editLinkedin: 'Edit LinkedIn',
  removeLinkedin: 'Remove LinkedIn',
  openLinkedin: 'Open LinkedIn',
  saveLinkedin: 'Save',
  linkedinPlaceholder: 'linkedin.com/in/name',
  linkedinInvalid:
    'Enter a LinkedIn profile link, such as linkedin.com/in/name.',
  role: 'Role',
  addRole: 'Add role',
  editRole: 'Edit role',
  removeRole: 'Remove role',
  saveRole: 'Save',
  rolePlaceholder: 'Owner',
  roleRequired: 'Enter a role.',
  roleAtLimit: {
    one: 'Up to {{count}} character.',
    other: 'Up to {{count}} characters.',
  },
  roleCut: {
    one: 'Pasted text cut to {{count}} character.',
    other: 'Pasted text cut to {{count}} characters.',
  },
  roleInvalid: {
    one: 'Enter a role of up to {{count}} character.',
    other: 'Enter a role of up to {{count}} characters.',
  },
  domain: 'Domain',
  domains: 'Domains',
  addDomain: 'Add domain',
  manageCompanyDomain: 'Domain options for {{domain}}',
  companyDomainLabel: 'Domain: {{domain}}',
  companyDomainSummary: {
    one: 'Domain: {{domain}} and {{count}} more',
    other: 'Domain: {{domain}} and {{count}} more',
  },
  removeCompanyDomainNamed: 'Remove {{domain}}',
  openCompanyWebsite: 'Open {{domain}}',
  openWebsite: 'Open website',
  copyCompanyWebsiteLink: 'Copy link to {{domain}}',
  copyLink: 'Copy link',
  companyDomainPlaceholder: 'example.com',
  companyDomainEnter: 'Enter a valid domain like example.com',
  companyDomainAddHelp:
    'Mail and new contacts from this domain go to this company.',
  companyDomainRemoveHelp:
    'Contacts and email history stay. New mail from this domain is no longer filed under this company.',
  companyDomainTaken: '{{company}} already has this domain.',
  companyDomainTakenHidden: 'A company you can’t see already has this domain.',
  companyDomainInvalid:
    'This domain can’t be added. Enter a company domain such as example.com; personal email providers can’t be added.',
  companyDomainNamesCompany:
    'The company is named after this domain. Rename the company first.',
  companyDomainAdminRequired:
    'Email sync is off for this company, so only a team admin can remove its domains.',
  companyDomainUnavailable: 'This company is no longer available to edit.',

  navigation: 'CRM navigation',
  records: 'Records',
  recordsNavigation: 'CRM records',
  viewsNavigation: 'CRM views',
  companies: 'Companies',
  people: 'People',
  salesTasks: 'Sales Tasks',
  salesEmail: 'Sales Email',
  salesNotes: 'Sales Notes',
  salesCalls: 'Sales Calls',
  searchSalesTasks: 'Search sales tasks',
  searchSalesEmail: 'Search sales email',
  searchSalesNotes: 'Search sales notes',
  searchSalesCalls: 'Search sales calls',
  pipelines: 'Pipelines',
  pipelineEntryPrivate: 'Private pipeline',
  pipelineEntryOpen: 'Open {{name}}',
  pipelineEntryShowMore: {
    one: 'Show {{count}} more',
    other: 'Show {{count}} more',
  },
  pipelineEntryShowLess: 'Show less',
  pipelineEntryEmptyFields: {
    one: '{{count}} empty field',
    other: '{{count}} empty fields',
  },
  pipelineEntryEmptyFieldsLabel: {
    one: '{{count}} empty field: {{names}}',
    other: '{{count}} empty fields: {{names}}',
  },
  pipelineEntryEmpty: 'Empty',
  pipelinesNavigation: 'CRM pipelines',
  newPipeline: 'New pipeline',
  pipelineTeam: 'Team',
  pipelinePrivate: 'Private',
  loadingPipelines: 'Loading pipelines',
  pipelinesLoadFailed: 'Could not load pipelines. Retry',
  addToPipeline: 'Add to pipeline',
  addToPipelineNoCompanyPipelines: 'No company pipelines yet',
  addToPipelineNoContactPipelines: 'No contact pipelines yet',
  addToPipelineReadOnly: "You can't add records to this pipeline",
  addToPipelineBack: 'Back to pipelines',
  addToPipelineContactAlreadyIn: 'This contact is already in this pipeline',
  addToPipelineInStages: 'In {{stages}}',
  addToPipelineIn: 'Already in this pipeline',
  addToPipelineLoadingStages: 'Loading stages',
  addToPipelineStagesFailed: 'Could not load stages',
  addToPipelineFormFailed: 'Could not open {{pipeline}}. Try again.',
  addToPipelineNoStages: 'Add to {{pipeline}}',
  addToPipelineUncertain:
    'Could not confirm the add to {{pipeline}}. Check its Pipelines card before trying again.',
  addedToPipeline: 'Added to {{pipeline}}',
  addedToPipelineStage: 'Added to {{pipeline}} at {{stage}}',
  lists: 'Lists',
  listsNavigation: 'Company lists',
  newList: 'New list',
  toolsNavigation: 'CRM tools',
  import: 'Import',
  export: 'Export',
  pipelineImportTitle: 'Import into {{pipeline}}',
  pipelineImportCompaniesDescription:
    'Upload a CSV with a Domain column and, optionally, a Company column, such as a pipeline export. Other columns fill the pipeline columns with the same name. Missing companies are added to your CRM.',
  pipelineImportContactsDescription:
    'Upload a CSV with an Email column and, optionally, a Contact column, such as a pipeline export. Other columns fill the pipeline columns with the same name. Missing contacts are added to your CRM.',
  pipelineImportFile: 'Pipeline CSV',
  pipelineImportReady: {
    one: '{{count}} entry ready to import.',
    other: '{{count}} entries ready to import.',
  },
  pipelineImportFills: 'Fills {{columns}}.',
  pipelineImportIgnored: 'Skips columns this pipeline can’t fill: {{columns}}.',
  pipelineImportNoDomain: {
    one: 'Skips {{count}} row without a domain.',
    other: 'Skips {{count}} rows without a domain.',
  },
  pipelineImportNoEmail: {
    one: 'Skips {{count}} row without an email.',
    other: 'Skips {{count}} rows without an email.',
  },
  pipelineImportInvalidCells: {
    one: 'Leaves {{count}} value empty that doesn’t fit its column.',
    other: 'Leaves {{count}} values empty that don’t fit their column.',
  },
  pipelineImportInvalidPhones: {
    one: 'Skips {{count}} invalid phone number.',
    other: 'Skips {{count}} invalid phone numbers.',
  },
  pipelineImportExtraPhones: {
    one: 'Skips {{count}} phone number past a person’s 10.',
    other: 'Skips {{count}} phone numbers past a person’s 10.',
  },
  pipelineImportUnsupportedRows: {
    one: 'Skips {{count}} row with an unsupported Outcome or currency.',
    other: 'Skips {{count}} rows with unsupported Outcome or currency values.',
  },
  pipelineImportAdded: {
    one: '{{count}} entry added.',
    other: '{{count}} entries added.',
  },
  pipelineImportPresent: { other: '{{count}} already in this pipeline.' },
  pipelineImportUnresolvedCompanies: {
    one: '{{count}} company could not be found or added to your CRM, such as a personal domain like gmail.com. Import again to retry it.',
    other:
      '{{count}} companies could not be found or added to your CRM, such as personal domains like gmail.com. Import again to retry them.',
  },
  pipelineImportUnresolvedContacts: {
    one: '{{count}} contact could not be found or added to your CRM, such as a personal domain like gmail.com. Import again to retry it.',
    other:
      '{{count}} contacts could not be found or added to your CRM, such as personal domains like gmail.com. Import again to retry them.',
  },
  pipelineImportRun: 'Import',
  pipelineImportReading: 'Reading…',
  pipelineImportCompaniesMatched: {
    one: 'Importing… {{count}} company matched',
    other: 'Importing… {{count}} companies matched',
  },
  pipelineImportContactsMatched: {
    one: 'Importing… {{count}} contact matched',
    other: 'Importing… {{count}} contacts matched',
  },
  pipelineImportNoDomainColumn:
    'Include a Domain column, with domains like acme.com.',
  pipelineImportNoEmailColumn:
    'Include an Email column, with addresses like sam@example.com.',
  pipelineImportNoRows: 'No rows name a company or contact.',
  pipelineImportUnsupportedValues:
    'Rows contain unsupported Outcome or currency values. Use the options shown in the pipeline.',
  pipelineImportReadFailed: 'Could not read this pipeline. Please try again.',
  pipelineImportChooseAgain: 'Choose the CSV again.',
  pipelineImportPhonesLoading:
    'Phone settings are loading. Retry when they are ready.',
  pipelineImportFailed:
    'Could not finish the import. Retry to add the rows that are still missing.',
  pipelineTrashTitle: 'Trash pipeline?',
  pipelineTrashBody: 'The pipeline and its entries will move to Trash.',
  pipelineTrashBodyTracked:
    'The pipeline and its entries will move to Trash. The companies and contacts remain in your CRM.',
  pipelineTrashConfirm: 'Trash',
  pipelineTrashAction: 'Trash pipeline',
  pipelineTrashFailed: 'Could not trash this pipeline. Please try again.',
  pipelineRenameTitle: 'Rename pipeline',
  pipelineRenameName: 'Name',
  pipelineRenamePlaceholder: 'Sales pipeline',
  pipelineRenameFailed: 'Could not rename this pipeline. Please try again.',
  pipelineRenameSave: 'Save name',
  pipelineRenameSaving: 'Saving…',
  settings: 'Settings',
  settingsLabel: 'CRM settings',
  dealsSettingsTitle: 'Deals',
  defaultCurrency: 'Default currency',
  defaultCurrencyDescription: 'Existing deals keep their currency.',
  defaultCurrencyAdminOnly:
    'Existing deals keep their currency. Only team admins can change this.',
  savingSettings: 'Saving',
  pipelineTrack: 'Track',
  pipelineTrackChoice: 'Track {{choice}}',
  pipelineTrackCompanies: 'Companies',
  pipelineTrackContacts: 'Contacts',
  pipelineTrackGeneric: 'Generic',
  pipelineTrackCompaniesDescription:
    'One row per company, for deals, accounts, or partners.',
  pipelineTrackContactsDescription:
    'One row per person, for hiring, outreach, or follow-ups.',
  pipelineTrackGenericDescription:
    'Rows you name yourself, not linked to a company or contact.',
  addEntry: 'Add entry',
  customerContact: 'Customer / Contact',
  searchCustomerContact: 'Search customers and contacts...',
  noCustomerContactFound: 'No customers or contacts found',
  stageRequirements: 'Stage requirements',
  stageRequirementsDescription:
    'Choose fields that must be filled before a deal enters a stage.',
  stageField: 'Stage field',
  chooseStageField: 'Choose stage field',
  requiredStage: 'Required stage',
  chooseStage: 'Choose stage',
  stageOptionRequired: 'Add a stage option to a single-select field first.',
  stageRequirementsLifecycle:
    'Renaming keeps requirements. Deleting a stage or field removes its requirements. Existing deals stay in their stage.',
  stageRequirementsSaveFailed:
    'Could not save requirements. Your selections are kept; try again.',
  savingRequirements: 'Saving…',
  saveRequirements: 'Save requirements',
  privacyTeamTitle: 'Blocked domains',
  privacyPersonalTitle: 'My blocked domains',
  privacyTeamDescription:
    'Hides every thread with someone at these domains or their subdomains from everyone’s shared email, past and future. Only admins can remove a domain.',
  privacyPersonalDescription:
    'Works like the team’s blocked domains, for your email only. A teammate’s copy can still be shared.',
  privacyNoDomains: 'No domains blocked.',
  privacyRemove: 'Remove',
  privacyRemoveDomain: 'Remove {{domain}}',
  privacyArchivedCompanyDomainsNote:
    'Archived companies — restore a company to remove its domain.',
  privacyOpenArchivedCompany: 'Open company',
  privacyOpenArchivedCompanyLabel: 'Open the archived company for {{domain}}',
  privacyArchivedCompanyConflict:
    'This domain’s company is archived. Restore the company first to remove this domain.',
  privacyTeamDomainLabel: 'Domain to block for the team',
  privacyPersonalDomainLabel: 'Domain to block for my emails',
  privacyDomainPlaceholder: 'example.com',
  privacyCompanyMailboxDomain:
    "Colleagues on a mailbox's own company domain are already kept out of the CRM. Blocking this domain would hide all of that mailbox's email.",
  privacyPersonalMailboxDomain:
    "Blocking this domain would hide all of a connected mailbox's email from the CRM.",
  privacyAddDomain: 'Add domain',
  privacyLoadFailed: 'Email settings could not be loaded.',
  privacyLoading: 'Loading email settings…',
  privacyRetry: 'Retry',
  privacyContributionTitle: 'Your email contribution',
  policyStoppedSharedSection: 'Shared inbox',
  privacyConnect: 'No email connected',
  privacyConnectEmail: 'Connect email',
  privacyOn: 'Sharing on',
  privacyOff: 'Sharing off',
  privacyStoppingStatus: 'Stopping sharing…',
  privacyConsentDescription:
    'Shares the full content of this mailbox’s past and future email with your team, except blocked threads. If you stop later, you can remove the companies and people only this mailbox added. Review both blocked-domain lists below first.',
  privacyStopDescription:
    'Stopping withdraws your email from CRM. You can then remove the companies and people only your mailbox added.',
  removalCompanies: {
    one: '{{count}} company',
    other: '{{count}} companies',
  },
  removalPeople: {
    one: '{{count}} person',
    other: '{{count}} people',
  },
  removalCompaniesAndPeople: '{{companies}} and {{people}}',
  removalOwnTitle: 'Also remove the {{records}} only your mailbox added?',
  removalOwnBody:
    'They stay in Trash in Settings → CRM for 30 days. Records someone worked on or another mailbox also found stay in CRM.',
  removalAdminTitle: 'Remove the {{records}} only {{mailbox}} added?',
  removalAdminBody:
    'They stay in Trash for 30 days. Records someone worked on or another mailbox also found stay in CRM.',
  removalStopsSharing: 'This also stops sharing from this mailbox.',
  removalArchivedCompanies: {
    one: 'This includes {{count}} archived company. Mail from its domains can add it again.',
    other:
      'This includes {{count}} archived companies. Mail from their domains can add them again.',
  },
  removalChanged:
    'What this mailbox added changed since you were asked. These are the new counts.',
  removalUnconfirmed:
    'Couldn’t confirm the removal. Remove again to finish it; nothing is removed twice.',
  removalRemove: 'Remove',
  removalKeep: 'Keep',
  removalDone: 'Moved {{records}} to Trash.',
  removalNothing: 'Nothing only this mailbox added is left to remove.',
  removalFailed: 'Couldn’t remove these records. Try again.',
  removalCheckFailed: 'Couldn’t check what this mailbox added. Try again.',
  removalChecking: 'Checking what only your mailbox added…',
  removalCheckingShared: 'Checking what only this inbox added…',
  removalUnavailable: 'This mailbox’s records can’t be removed any more.',
  sharedInboxesTitle: 'Shared inboxes',
  sharedInboxSummary: 'Shared inbox · {{status}}',
  deletionTitle: 'Delete {{records}}?',
  deletionTitleOne: 'Delete {{name}}?',
  deletionTrash: {
    one: 'It stays in Trash in Settings → CRM for 30 days.',
    other: 'They stay in Trash in Settings → CRM for 30 days.',
  },
  deletionCompanyPeople: {
    one: '{{count}} person goes with their company.',
    other: '{{count}} people go with their company.',
  },
  deletionDiscussions: {
    one: '{{count}} discussion goes too.',
    other: '{{count}} discussions go too.',
  },
  deletionPipelines: {
    one: 'Entries in {{count}} pipeline go after 30 days.',
    other: 'Entries in {{count}} pipelines go after 30 days.',
  },
  deletionBlockDomain: 'Block mail from {{domain}}',
  deletionBlockDomains: {
    one: 'Block mail from {{domain}} and {{count}} more domain',
    other: 'Block mail from {{domain}} and {{count}} more domains',
  },
  deletionMailReturns: {
    one: 'New mail can add it again.',
    other: 'New mail can add them again.',
  },
  deletionChanged:
    'What this deletes changed since you were asked. These are the new counts.',
  deletionUnconfirmed:
    'Couldn’t confirm the deletion. Delete again to finish it; nothing is deleted twice.',
  deletionFailed: 'Couldn’t delete. Try again.',
  deletionCheckFailed: 'Couldn’t check what this deletes. Try again.',
  deletionPermission: 'Your role can’t delete companies and people here.',
  deletionTooLarge: 'That’s too many to delete at once. Select fewer.',
  deletionUnavailable: {
    one: 'It was already deleted, or you can’t see it.',
    other: 'These were already deleted, or you can’t see them.',
  },
  deletionReviewRecords: 'Companies and people to delete',
  deletionReviewMore: {
    one: 'and {{count}} more',
    other: 'and {{count}} more',
  },
  deletionReviewLoadingRecord: 'Loading record',
  sharedMailboxesTitle: 'Shared mailboxes',
  sharedMailboxSharing: 'Shares with CRM',
  sharedMailboxStopped: 'Stopped sharing',
  sharedMailboxRemove: 'Remove',
  sharedMailboxRemoveLabel: 'Remove what {{mailbox}} added',
  sharedMailboxesLoadFailed: 'Couldn’t load shared mailboxes.',
  trashTitle: 'Trash',
  trashFrom: 'From {{mailbox}}',
  trashDeletedBy: 'Deleted by {{name}}',
  trashSummary:
    '{{records}} · Removed {{removed}} by {{name}} · Deleted for good {{purge}}',
  trashDeletionSummary:
    '{{records}} · {{removed}} · Deleted for good {{purge}}',
  trashView: 'View',
  trashViewLabel:
    'View the {{records}} removed from {{mailbox}} on {{removed}}',
  trashDeletionViewLabel:
    'View the {{records}} {{name}} deleted on {{removed}}',
  trashRestoreAll: 'Restore all',
  trashRestoreAllLabel:
    'Restore all: {{records}} removed from {{mailbox}} on {{removed}}',
  trashDeletionRestoreAllLabel:
    'Restore all: {{records}} {{name}} deleted on {{removed}}',
  trashRestore: 'Restore',
  trashRestoreLabel: 'Restore {{name}}',
  trashLoadFailed: 'Couldn’t load the Trash.',
  trashDetailDescription: '{{records}} · Deleted for good {{purge}}.',
  trashCompanies: 'Companies',
  trashPeople: 'People',
  trashArchived: 'Archived',
  trashUnlisted: {
    one: '{{count}} more record isn’t listed. Restore all restores it too.',
    other:
      '{{count}} more records aren’t listed. Restore all restores them too.',
  },
  trashGone: 'This removal is no longer in the Trash.',
  trashRestored: 'Restored {{records}}.',
  trashRestoredUncounted: 'Restored.',
  trashSkipped:
    '{{records}} stayed out because CRM has their domain or address again.',
  trashRestoreFailed: 'Couldn’t restore. Try again.',
  trashPipelineSummary: 'Pipeline · Trashed {{trashed}}',
  trashPipelineRestored: 'Restored {{name}}.',
  trashPipelineGone: 'This pipeline is no longer in the Trash.',
  trashRestorePermission:
    'Ask a team admin or owner to restore deleted records.',
  trashRestorePermissionOwner: 'Ask a team owner to restore deleted records.',
  privacyReviewBlacklists:
    'Review both blocked-domain lists below before you share.',
  privacyStop: 'Stop sharing my emails',
  privacyStopping: 'Stopping…',
  privacyShare: 'Share my emails with CRM',
  privacyShareMailbox: 'Share',
  privacyShareMailboxLabel: 'Share {{mailbox}} with CRM',
  privacyStopMailbox: 'Stop sharing',
  privacyStopMailboxLabel: 'Stop sharing {{mailbox}}',
  privacyChangeMailboxLabel: 'Change sharing for {{mailbox}}',
  privacyViewRulesMailboxLabel: 'View rules for {{mailbox}}',
  privacyBanner: 'Your emails aren’t contributing to CRM.',
  privacyReview: 'Review and opt in',
  privacyDialogTitle: 'Contribute your emails to CRM',
  privacyClose: 'Close',
  privacyCompanySettings: 'Email contribution settings',
  privacyCompanyDescription:
    'Manage your mailbox contribution and excluded domains. Email exclusions preserve company and contact records.',
  privacyUpdateFailed: 'Could not update CRM email settings',
  privacyRefreshFailed:
    'Your email settings were saved, but some views could not refresh. Reload to see the latest state.',
  mergeWith: 'Merge with…',
  mergeCompanies: 'Merge companies',
  mergeButton: 'Merge',
  select: 'Select',
  mergePickTitle: 'Merge with another company',
  mergePickDescription: 'Choose the companies that are the same as {{name}}.',
  mergeSearchLabel: 'Search companies',
  mergeSearchPlaceholder: 'Search by name or domain',
  mergeNoMatches: 'No other companies match.',
  mergeSearchFailed: 'Couldn’t search companies.',
  mergeTooMany: { other: 'A merge takes at most {{count}} companies.' },
  mergeKeepTitle: 'Merge companies',
  mergeKeepDescription:
    'Choose the company to keep. It keeps its name, primary domain and values. Everything else moves into it.',
  mergeKeepLabel: 'Company to keep',
  mergeContinue: 'Continue',
  mergeReviewAction: 'Review merge',
  mergeReviewTitle: 'Merge into {{name}}',
  mergeReviewDescription: {
    one: '{{names}} goes away. Links to it open {{name}}.',
    other: '{{names}} go away. Links to them open {{name}}.',
  },
  mergeDomains: 'Domains',
  mergePrimary: 'Primary',
  mergeMovesTo: 'Moves to {{name}}',
  mergeMovesNothing: 'Nothing else is attached to it.',
  mergeMovePeople: { one: '{{count}} person', other: '{{count}} people' },
  mergeMoveEntries: {
    one: '{{count}} pipeline entry',
    other: '{{count}} pipeline entries',
  },
  mergeMoveLinks: {
    one: '{{count}} linked item',
    other: '{{count}} linked items',
  },
  mergeMoveMessages: {
    one: '{{count}} discussion message',
    other: '{{count}} discussion messages',
  },
  mergePipelines: 'Pipelines',
  mergeSharedPipeline: {
    one: '{{pipeline}}: {{count}} entry after the merge',
    other: '{{pipeline}}: {{count}} separate entries after the merge',
  },
  mergeConflicts: 'Different values',
  mergeConflictKept: 'Kept',
  mergeConflictDropped: 'Dropped',
  mergeConflictValue: 'A value',
  mergeEmailSync: 'Email sync',
  mergeSyncOn: 'Stays on for {{name}}',
  mergeSyncOff: 'Stays off for {{name}}',
  mergeSyncKeptOut: 'Mail from {{domains}} stays out',
  mergeSharing: 'Teammates’ email sharing',
  mergeSharingDescription: {
    one: '{{count}} teammate shares mail from a company being merged.',
    other: '{{count}} teammates share mail from a company being merged.',
  },
  mergeSharingLabel: 'Their sharing',
  mergeSharingKeep: 'Keep sharing the same mail',
  mergeSharingStop: 'Stop sharing it',
  mergeSharingTooLarge:
    'Keeping it would need more rules than their sharing can hold.',
  mergeUndoWarning: 'This can’t be undone.',
  mergeConfirm: {
    one: 'Merge {{count}} company',
    other: 'Merge {{count}} companies',
  },
  mergeMerging: 'Merging…',
  mergeSameAddressTitle: 'Two people here have the same email address',
  mergeSameAddressBody:
    'A company lists an address only once, and merging companies doesn’t merge people. Take one of them out of its company, then merge again.',
  mergeSameAddressPerson: '{{name}} ({{address}}) in {{company}}',
  mergeSameAddressPeopleBlocked:
    'Merging these companies merges the people who share an address too, but some of them can’t be merged yet.',
  mergePeopleGroupArchived:
    'Restore {{names}} to merge them with these companies.',
  mergeRestorePeople: 'Restore',
  mergeRestorePeopleLabel: 'Restore {{names}}',
  mergeRestoreFailed: 'Couldn’t restore {{names}}. Try again.',
  mergePeopleGroupTooMany: {
    other:
      '{{count}} people share {{address}}, more than one merge takes ({{max}}).',
  },
  mergePeopleTooManyGroups: {
    other:
      '{{count}} groups of people share addresses across these companies, more than one merge takes ({{max}}). Merge fewer companies at a time.',
  },
  mergePeopleGroupsTitle: 'People in more than one of these companies',
  mergePeopleGroupsBody:
    'Each group shares an email address, so the merge makes them one person. Choose whom to keep.',
  mergePeopleGroupKeepLabel: 'Person to keep for {{address}}',
  mergePeopleGroupPerson: '{{name}} in {{company}}',
  mergeArchived: 'Archived',
  mergeBlockedTitle: 'These companies can’t be merged yet',
  mergeNothingChanged: 'Nothing has changed.',
  mergeStale: 'Something changed since the review. Check it again.',
  mergeUnconfirmed:
    'We couldn’t confirm the merge. Merge again to finish it; it won’t run twice.',
  mergeAvailabilityUnknown:
    'We couldn’t check whether merging is on for your team. Try again.',
  mergeReviewUnanswered: 'We couldn’t load the review. Try again.',
  mergeWaitingForConnection:
    'You’re offline. The merge finishes when you’re back online, and you can close this.',
  mergeHeld:
    'Sending the merge is taking longer than usual. It finishes on its own, and you can close this.',
  mergeNotFinished: 'The merge into {{name}} didn’t finish. {{reason}}',
  mergeUnconfirmedClosed:
    'We couldn’t confirm the merge into {{name}}. If they’re still listed separately, merge them again.',
  mergeStaleClosed:
    'Something changed since the review. Start the merge again.',
  mergeRefusePermission: 'Only team admins and owners can merge companies.',
  mergeRefuseUnavailable:
    'Merging companies isn’t available for your team yet.',
  mergeRefuseMissing: 'One of these companies no longer exists.',
  mergeRefuseArchived: 'One of these companies is archived. Restore it first.',
  mergeRefuseMerged: 'One of these companies was already merged into another.',
  mergeRefuseTooLarge:
    'Keeping teammates’ sharing would need more rules than their sharing can hold. Choose to stop sharing it.',
  mergeRefuseGeneric: 'These companies couldn’t be merged.',
  mergeDone: 'Companies merged',
  mergeDoneDetail: {
    one: '{{names}} is now part of {{name}}.',
    other: '{{names}} are now part of {{name}}.',
  },
  mergeOpen: 'Open',
  mergePeople: 'Merge people',
  mergePeoplePickTitle: 'Merge with another person',
  mergePeoplePickDescription: 'Choose the people who are the same as {{name}}.',
  mergePeopleSearchLabel: 'Search people',
  mergePeopleSearchPlaceholder: 'Search by name or email',
  mergePeopleNoMatches: 'No other people match.',
  mergePeopleSearchFailed: 'Couldn’t search people.',
  mergePeopleTooMany: { other: 'A merge takes at most {{count}} people.' },
  mergePeopleKeepTitle: 'Merge people',
  mergePeopleKeepDescription:
    'Choose the person to keep. They keep their name, company, primary address and values. Everything else moves to them.',
  mergePeopleKeepLabel: 'Person to keep',
  mergePeopleReviewDescription: {
    one: '{{names}} goes away. Links to them open {{name}}.',
    other: '{{names}} go away. Links to them open {{name}}.',
  },
  mergeAddresses: 'Addresses',
  mergePeopleMovesNothing: 'Nothing else is attached to them.',
  mergePeopleSharingDescription: {
    one: '{{count}} teammate shares mail from a person being merged.',
    other: '{{count}} teammates share mail from a person being merged.',
  },
  mergePeopleConfirm: {
    one: 'Merge {{count}} person',
    other: 'Merge {{count}} people',
  },
  mergeDifferentCompaniesTitle:
    'Some of these people are under other companies',
  mergeDifferentCompaniesBody:
    'Someone under another company with a work address, or no address, can’t change company in a merge. Merge their companies first, or keep someone filed under theirs.',
  mergeDifferentCompaniesPerson: '{{name}} in {{company}}',
  mergePeopleBlockedTitle: 'These people can’t be merged yet',
  mergePeopleRefusePermission: 'Only team admins and owners can merge people.',
  mergePeopleRefuseUnavailable:
    'Merging people isn’t available for your team yet.',
  mergePeopleRefuseMissing: 'One of these people no longer exists.',
  mergePeopleRefuseArchived:
    'One of these people is archived. Restore them first.',
  mergePeopleRefuseMerged:
    'One of these people was already merged into someone else.',
  mergePeopleRefuseGeneric: 'These people couldn’t be merged.',
  mergePeopleDone: 'People merged',
  mergePeopleDoneDetail: {
    one: '{{names}} is merged into {{name}}.',
    other: '{{names}} are merged into {{name}}.',
  },
  // A contact chip whose address matches no one in the team's CRM.
  mentionContactNotFound: 'This person isn’t in your CRM.',
  mentionCompanyNotFound: 'This company isn’t in your CRM.',
  // A contact chip whose CRM lookup failed (offline, or the server refused).
  mentionContactLookupFailed: 'Couldn’t open this person.',
  mentionCompanyLookupFailed: 'Couldn’t open this company.',
  // The foot of a contact chip's hover card, which only a pointer opens.
  mentionContactCardHint: 'Click to view contact details',
  mentionCompanyCardHint: 'Click to view company details',
};
