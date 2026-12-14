import type { MacroOpts } from './config';
import { AccountManagerNamespace } from './entities/account-managers/namespace';
import { ActivityNamespace } from './entities/activity/namespace';
import { AgentApprovalNamespace } from './entities/agent-approvals/namespace';
import { AgentMailboxNamespace } from './entities/agent-mailbox/namespace';
import { AgentSessionNamespace } from './entities/agent-sessions/namespace';
import { AgentNamespace } from './entities/agents/namespace';
import { AiNamespace } from './entities/ai/namespace';
import { ApiKeyNamespace } from './entities/api-keys/namespace';
import { ArtifactNamespace } from './entities/artifacts/namespace';
import { AudioNamespace } from './entities/audio/namespace';
import { BotsNamespace } from './entities/bots/namespace';
import { CalendarNamespace } from './entities/calendar/namespace';
import { CallRecordNamespace } from './entities/calls/namespace';
import { ChannelNamespace } from './entities/channels/namespace';
import { ChatNamespace } from './entities/chats/namespace';
import { ConnectedAppNamespace } from './entities/connected-apps/namespace';
import { CrmNamespace } from './entities/crm/namespace';
import { DatabaseNamespace } from './entities/databases/namespace';
import { DocumentNamespace } from './entities/documents/namespace';
import { EmailNamespace } from './entities/email/namespace';
import { EntityMentionNamespace } from './entities/entity-mentions/namespace';
import { ExternalChatsNamespace } from './entities/external-chat/namespace';
import { FavoritesNamespace } from './entities/favorites/namespace';
import { ForeignEntityNamespace } from './entities/foreign/namespace';
import { FormNamespace } from './entities/forms/namespace';
import { GithubPullRequestNamespace } from './entities/github-pull-requests/namespace';
import { HarnessNamespace } from './entities/harnesses/namespace';
import { ImagesNamespace } from './entities/images/namespace';
import { ImportNamespace } from './entities/imports/namespace';
import { InitiativeNamespace } from './entities/initiatives/namespace';
import { MeNamespace } from './entities/me/namespace';
import { MeetingNamespace } from './entities/meetings/namespace';
import { MemoryNamespace } from './entities/memory/namespace';
import { NotificationNamespace } from './entities/notifications/namespace';
import { PasswordNamespace } from './entities/passwords/namespace';
import { PinsNamespace } from './entities/pins/namespace';
import { ProjectTemplateNamespace } from './entities/project-templates/namespace';
import { ProjectNamespace } from './entities/projects/namespace';
import { PropertiesNamespace } from './entities/properties/namespace';
import { ReferralNamespace } from './entities/referrals/namespace';
import { RoutineNamespace } from './entities/routines/namespace';
import { SavedViewsNamespace } from './entities/saved-views/namespace';
import { SearchNamespace } from './entities/search/namespace';
import { SuggestionNamespace } from './entities/suggestions/namespace';
import { TaskTemplateNamespace } from './entities/task-templates/namespace';
import { TaskNamespace } from './entities/tasks/namespace';
import { TeamNamespace } from './entities/teams/namespace';
import { TimeNamespace } from './entities/time/namespace';
import { UiNamespace } from './entities/ui/namespace';
import { UnfurlNamespace } from './entities/unfurls/namespace';
import { UserNamespace } from './entities/users/namespace';
import type { User } from './entities/users/user';
import { WebNamespace } from './entities/web/namespace';
import { WebhooksNamespace } from './entities/webhooks/namespace';
import { WhatsAppNamespace } from './entities/whatsapp/namespace';
import { WorkspaceNamespace } from './entities/workspace/namespace';
import { MacroEvents } from './events/receiver';
import { MacroClient } from './utils/client';

export type {
  AccountManagerScope,
  AppearanceColor,
  AppearanceIcon,
  EntityAppearance,
  TemplateDate,
  TemplateDates,
} from '../generated/storage/types.gen';
export type { MacroOpts } from './config';
export {
  ACCOUNT_MANAGER_SCOPES,
  type AccountManagerGrant,
} from './entities/account-managers/grant';
export type { AgentAccountManagement } from './entities/account-managers/namespace';
export type {
  ActivityAction,
  ActivityEvent,
  ActivityRange,
} from './entities/activity/namespace';
export type {
  AgentSession,
  CreateManagedSessionOptions,
  SessionPullRequest,
} from './entities/agent-sessions/agent-session';
export { CodeExecution } from './entities/agent-sessions/code-execution';
export type { QueuedAction } from './entities/agent-sessions/queued-action';
export type {
  AiFeature,
  AiUsageLedgerEntry,
  AiUsageLedgerOptions,
  AiUsagePrice,
  DecisionRequest,
  DecisionResponse,
  StructuredCompletionRequest,
  StructuredCompletionResponse,
} from './entities/ai/namespace';
export type { Booking } from './entities/calendar/booking';
export type { BookingLink } from './entities/calendar/booking-link';
export type {
  BookingInsightsQuery,
  BookingLinkListing,
  BookingScope,
} from './entities/calendar/booking-namespace';
export type { Calendar } from './entities/calendar/calendar';
export type {
  CalendarEvent,
  DeleteEventOptions,
  InviteGuestsOptions,
  RsvpEventOptions,
  UpdateEventOptions,
} from './entities/calendar/event';
export type {
  ConfirmedEventOptions,
  CreateEventOptions,
} from './entities/calendar/namespace';
export type { CalendarReplacement } from './entities/calendar/replacement';
export { CallRecord } from './entities/calls/call-record';
export { CallConnection, type JoinOptions } from './entities/calls/connection';
export {
  AlreadyConnectedError,
  CallEndedError,
  InOtherCallError,
} from './entities/calls/errors';
export type { CallMessage } from './entities/calls/message';
export type { CallSummary } from './entities/calls/namespace';
export { CallParticipant } from './entities/calls/participant';
export type { Channel } from './entities/channels/channel';
export type { Message } from './entities/channels/message';
export type { Thread } from './entities/channels/thread';
export type { Chat } from './entities/chats/chat';
export {
  ConnectedApp,
  ConnectedTool,
} from './entities/connected-apps/connected-app';
export { Connector } from './entities/connected-apps/connector';
export { ConnectedAppNamespace } from './entities/connected-apps/namespace';
export type { Company } from './entities/crm/company';
export type { Contact } from './entities/crm/contact';
export type {
  CrmEmailCorrespondent,
  CrmEmailCorrespondentDomain,
  CrmEmailCorrespondentGroup,
  CrmEmailCorrespondents,
  CrmEmailPolicy,
  CrmEmailPolicyHistoryEvent,
  CrmEmailPolicyResult,
  CrmEmailPolicyToken,
  CrmEmailPolicyWriteOptions,
  CrmEmailPrivacyMailbox,
  CrmEmailPrivacySettings,
  CrmEmailRuleValidation,
  CrmExcludedEmailThread,
  CrmSharedInboxPrivacy,
} from './entities/crm-email-privacy/email-privacy';
export {
  type CrmEmailPreviewState,
  CrmEmailRulePreview,
} from './entities/crm-email-privacy/email-rule-preview';
export {
  type CrmEmailRuleDefinition,
  CrmEmailRuleRevision,
} from './entities/crm-email-privacy/email-rule-revision';
export type {
  CrmEmailRule,
  CrmEmailRuleSet,
} from './entities/crm-email-privacy/email-rules';
export {
  type CrmDeletion,
  type CrmDeletionOutcome,
  type CrmDeletionPreview,
  type CrmMailboxRemoval,
  type CrmMailboxRemovalOutcome,
  type CrmMailboxRemovalPreview,
  type CrmSharedMailbox,
  CrmSharedMailboxNamespace,
  type CrmTrashCompany,
  type CrmTrashContact,
  type CrmTrashEntry,
  CrmTrashNamespace,
  CrmTrashRemoval,
  type CrmTrashRestoreConflict,
  type CrmTrashRestoreOutcome,
} from './entities/crm-mailbox-removal/mailbox-removal';
export {
  type CrmCompanyMerge,
  type CrmCompanyMergeCommit,
  type CrmContactMerge,
  type CrmContactMergeCommit,
  CrmMergeNamespace,
  type CrmMergeOutcome,
  type CrmMergePreview,
  type CrmPeopleMerge,
} from './entities/crm-merges/merges';
export type { DatabaseColumn } from './entities/databases/column';
export {
  type AddColumnOptions,
  type ApplyOpsOptions,
  type ChangeColumnTypeOptions,
  type ColumnType,
  type ConvertIntoNewColumnOptions,
  type CreateDatabaseOptions,
  type Database,
  MacroOpRefusedError,
  type OpResultOf,
} from './entities/databases/database';
export type { DatabaseRow } from './entities/databases/row';
export type { DatabaseTable } from './entities/databases/table';
export type { DatabaseView } from './entities/databases/view';
export type { DatabaseWebhook } from './entities/databases/webhook';
export type { Comment } from './entities/documents/comment';
export type { CommentThread, Document } from './entities/documents/document';
export type { PresentationCopy } from './entities/documents/office-files';
export type { SystemSkill } from './entities/documents/system-skill';
export type { EmailAttachment } from './entities/email/attachment';
export type { Label } from './entities/email/label';
export type { Link } from './entities/email/link';
export type {
  ConfirmedEmailOptions,
  EmailMessage,
  ForwardEmailOptions,
  SentEmail,
} from './entities/email/message';
export type {
  EmailReadReceiptEvent,
  RecentEmailReadReceipt,
} from './entities/email/read-receipts';
export type {
  EmailReadReceipt,
  EmailThread,
  ReplyEmailOptions,
} from './entities/email/thread';
export type { Propertied, PropertyOptionDelta } from './entities/entity';
export type { ForeignEntity } from './entities/foreign/foreign-entity';
export {
  Form,
  type FormAnswer,
  type FormAnswerValue,
  type FormBookingStep,
  type FormBookingTarget,
  type FormEntityHandle,
  type FormLayoutResult,
  type FormQuestionPlacement,
  type FormQuestionTally,
  FormReference,
  type FormResponseSummary,
  type FormRules,
  type FormRuleTest,
  type FormSectionPlacement,
  type FormSubmissionOutcome,
  type MyFormResponse,
  type SavedFormResponse,
} from './entities/forms/form';
export { FormOption, FormQuestion } from './entities/forms/question';
export { FormResponse } from './entities/forms/response';
export { FormSection } from './entities/forms/section';
export type { ImportEntry, ImportedItem } from './entities/imports/entry';
export type {
  NotionPageImport,
  TrackedImport,
} from './entities/imports/namespace';
export type {
  DiscussionComment,
  DiscussionThread,
} from './entities/messages/discussion';
export type {
  NotificationLink,
  SendNotificationOptions,
  SendNotificationResult,
  SkippedNotificationRecipient,
} from './entities/notifications/namespace';
export type { Notification } from './entities/notifications/notification';
export type { CapturedProjectTemplate } from './entities/project-templates/namespace';
export {
  type CreateProjectTemplateOptions,
  type ProjectStarterConfiguration,
  type ProjectStarterTask,
  ProjectTemplate,
  type ProjectTemplateApplication,
  type ProjectTemplateOptions,
  type StarterAssignee,
  type UpdateProjectTemplateOptions,
} from './entities/project-templates/project-template';
export type { Project } from './entities/projects/project';
export type { PropertyDefinition } from './entities/properties/property-definition';
export type { PropertyOption } from './entities/properties/property-option';
export type {
  CreatedEntity,
  SpawnOptions,
} from './entities/routines/namespace';
export type {
  RoutineKnobOptions,
  RoutineRun,
  RoutineStepOptions,
  RoutineTemplate,
} from './entities/routines/routine';
export type { SimilarTask, Task } from './entities/tasks/task';
export type { Team, TeamMembership } from './entities/teams/team';
export {
  AppLink,
  UiNamespace,
  type UiOpenOptions,
  type UiOpenResult,
  type UiTarget,
} from './entities/ui/namespace';
export type { User } from './entities/users/user';
export type { Webhook } from './entities/webhooks/webhook';
export type { WorkspaceQuery } from './entities/workspace/query';
export type {
  ListenOptions,
  MacroEvents,
  SubscribedEvent,
  SubscribeOptions,
} from './events/receiver';
export {
  type EventStream,
  type EventStreamCloseReason,
  EventStreamRevokedError,
} from './events/subscribe';
export type {
  EventMap,
  EventName,
  EventPattern,
  EventPayload,
  MacroEvent,
} from './events/types';
export {
  type Cardable,
  card,
  type DocumentCardData,
  dateChip,
  documentCard,
  here,
  type Interpolation,
  type Mentionable,
  type MentionPart,
  msg,
  type RichMessage,
  type SimpleMention,
  toBody,
  wrapXml,
} from './mentions';
export type { RequestActivity } from './utils/activity';
export { MacroRateLimitedError } from './utils/unwrap';
/**
 * The authenticated SDK client; every namespace hangs off it.
 *
 * @routing Use when a request is only about the Macro SDK client itself or its shared plumbing, such as live events or an item's access requests; not any request about the user's content, people or settings.
 */
export class Macro<T extends MacroOpts = MacroOpts> {
  /** routines resources and operations. */
  readonly routines: RoutineNamespace;

  /** suggestions resources and operations. */
  readonly suggestions: SuggestionNamespace;

  /** unfurls resources and operations. */
  readonly unfurls: UnfurlNamespace;

  /** agents resources and operations. */
  readonly agents: AgentNamespace;

  /** initiatives resources and operations. */
  readonly initiatives: InitiativeNamespace;

  /** apiKeys resources and operations. */
  readonly apiKeys: ApiKeyNamespace;

  /** accountManagers resources and operations. */
  readonly accountManagers: AccountManagerNamespace;

  /** harnesses resources and operations. */
  readonly harnesses: HarnessNamespace;

  /** meetings resources and operations. */
  readonly meetings: MeetingNamespace;

  /** githubPullRequests resources and operations. */
  readonly githubPullRequests: GithubPullRequestNamespace;

  /** entityMentions resources and operations. */
  readonly entityMentions: EntityMentionNamespace;

  readonly agentSessions: AgentSessionNamespace;

  /** HTML pages published as Macro items, with their version history. */
  readonly artifacts: ArtifactNamespace;

  readonly ai: AiNamespace;

  readonly bots: BotsNamespace;

  readonly calendar: CalendarNamespace;

  readonly calls: CallRecordNamespace;

  readonly channels: ChannelNamespace;

  /** Chats from external providers (WhatsApp) added to Macro: read, share and send. */
  readonly externalChats: ExternalChatsNamespace;

  /** The current user's WhatsApp account and chat list; add chats from it. */
  readonly whatsapp: WhatsAppNamespace;

  /** An agent teammate's own mailbox: its address, messages, sends and replies. */
  readonly agentMailbox: AgentMailboxNamespace;

  /** The authenticated agent's requests for people to approve dangerous actions; agent API keys only. */
  readonly agentApprovals: AgentApprovalNamespace;

  readonly chats: ChatNamespace;

  readonly crm: CrmNamespace;

  readonly databases: DatabaseNamespace;

  readonly documents: DocumentNamespace;

  readonly email: EmailNamespace;

  /** Call the user's connected apps and MCP servers from a code execution. */
  readonly connectedApps: ConnectedAppNamespace;

  /** Open items in the Macro app tab the user prompted from. */
  readonly ui: UiNamespace;

  readonly favorites: FavoritesNamespace;

  readonly foreignEntities: ForeignEntityNamespace;

  /** Build forms and submit answers without granting respondents database access. */
  readonly forms: FormNamespace;

  /** Generate images with AI and attach them to messages. */
  readonly images: ImagesNamespace;

  /** Upload audio to attach to messages, where it plays inline. */
  readonly audio: AudioNamespace;
  /** The import ledger: external items proposed for, or copied into, Macro. */
  readonly imports: ImportNamespace;
  /** Search the public web and read web pages. */
  readonly web: WebNamespace;

  /** The acting user's private explicit memory. */
  readonly memory: MemoryNamespace;

  /** The acting user's own action history. */
  readonly activity: ActivityNamespace;
  /** Your own profile: set your name and profile picture. */
  readonly me: MeNamespace;

  readonly notifications: NotificationNamespace;

  readonly pins: PinsNamespace;

  readonly projects: ProjectNamespace;

  /** Reusable project defaults and starter tasks. */
  readonly projectTemplates: ProjectTemplateNamespace;

  readonly properties: PropertiesNamespace;

  /** Share the caller's referral link and email invites to join Macro. */
  readonly referrals: ReferralNamespace;

  /** Saved views: named filter definitions shown in a surface's sidebar, such as Email. */
  readonly savedViews: SavedViewsNamespace;

  /** The authenticated agent's view of its team vaults; agent API keys only. */
  readonly passwords: PasswordNamespace;

  readonly tasks: TaskNamespace;

  /** Search every kind of item at once: documents, email, channels, calls, events, sessions and chats. */
  readonly search: SearchNamespace;

  /** Reusable personal and team task fields, defaults, and description Markdown. */
  readonly taskTemplates: TaskTemplateNamespace;

  readonly teams: TeamNamespace;

  /** Your running timer, planned sessions and your own or your team's time; time is logged, planned and read on the task. */
  readonly time: TimeNamespace;

  readonly users: UserNamespace;

  readonly webhooks: WebhooksNamespace;

  /** Browse workspace activity with type, task, time, tag and inbox filters. */
  readonly workspace: WorkspaceNamespace;

  readonly events: MacroEvents;

  /** Base URL of the Macro web app, used to build entity URLs. */
  readonly webAppUrl: string;

  /** Direct access to the underlying hey-api service clients. */
  readonly _client: MacroClient;

  private readonly opts: T;

  constructor(opts: T) {
    this.opts = opts;
    const client = new MacroClient(opts);
    this._client = client;
    this.routines = new RoutineNamespace(client);
    this.suggestions = new SuggestionNamespace(client);
    this.unfurls = new UnfurlNamespace(client);
    this.agents = new AgentNamespace(client);
    this.initiatives = new InitiativeNamespace(client);
    this.apiKeys = new ApiKeyNamespace(client);
    this.accountManagers = new AccountManagerNamespace(client);
    this.me = new MeNamespace(client);
    this.harnesses = new HarnessNamespace(client);
    this.meetings = new MeetingNamespace(client);
    this.githubPullRequests = new GithubPullRequestNamespace(client);
    this.entityMentions = new EntityMentionNamespace(client);
    this.agentSessions = new AgentSessionNamespace(client);
    this.artifacts = new ArtifactNamespace(client);
    this.ai = new AiNamespace(client);
    this.bots = new BotsNamespace(client);
    this.calendar = new CalendarNamespace(client);
    this.calls = new CallRecordNamespace(client);
    this.channels = new ChannelNamespace(client);
    this.externalChats = new ExternalChatsNamespace(client);
    this.whatsapp = new WhatsAppNamespace(client);
    this.agentMailbox = new AgentMailboxNamespace(client);
    this.agentApprovals = new AgentApprovalNamespace(client);
    this.chats = new ChatNamespace(client);
    this.crm = new CrmNamespace(client);
    this.databases = new DatabaseNamespace(client);
    this.documents = new DocumentNamespace(client);
    this.email = new EmailNamespace(client);
    this.connectedApps = new ConnectedAppNamespace(client);
    this.ui = new UiNamespace(client);
    this.favorites = new FavoritesNamespace(client);
    this.foreignEntities = new ForeignEntityNamespace(client);
    this.forms = new FormNamespace(client);
    this.images = new ImagesNamespace(client);
    this.audio = new AudioNamespace(client);
    this.imports = new ImportNamespace(client);
    this.web = new WebNamespace(client);
    this.memory = new MemoryNamespace(client);
    this.activity = new ActivityNamespace(client);
    this.notifications = new NotificationNamespace(client);
    this.pins = new PinsNamespace(client);
    this.projects = new ProjectNamespace(client);
    this.projectTemplates = new ProjectTemplateNamespace(client);
    this.properties = new PropertiesNamespace(client);
    this.referrals = new ReferralNamespace(client);
    this.savedViews = new SavedViewsNamespace(client);
    this.search = new SearchNamespace(client);
    this.passwords = new PasswordNamespace(client);
    this.tasks = new TaskNamespace(client);
    this.taskTemplates = new TaskTemplateNamespace(client);
    this.teams = new TeamNamespace(client);
    this.time = new TimeNamespace(client);
    this.users = new UserNamespace(client);
    this.webhooks = new WebhooksNamespace(client);
    this.workspace = new WorkspaceNamespace(client);
    // Built here, not in MacroClient: the receiver imports every hydrated
    // entity, and entities import the client, so the client importing the
    // receiver would make module load order decide which class exists first.
    this.events = new MacroEvents(client, client.webhookSecret);
    this.webAppUrl = client.webAppUrl;
  }

  /**
   * The authenticated caller's mentionable principal — `bot|<uuid>` for bot
   * auth, `macro|<email>` for user auth — fetched once and cached.
   *
   * @readonly
   */
  myPrincipalId(): Promise<string> {
    return this._client.myPrincipalId();
  }

  /** Clone of this SDK acting on behalf of `user` (sent as
   * `x-macro-bot-for-macro-user-id`). Bot auth only — throws for user auth,
   * since a user token always acts as its own user.
   *
   * @readonly
   * @mcp-exclude Returns a new SDK client, which an MCP result cannot carry.
   * @agent-exclude Acting for another user is bot plumbing, not something an agent's program does.
   */
  requestedAs(user: User): Macro<T> {
    return new Macro({ ...this.opts, requestedAs: user.id });
  }
}

export {
  type ApprovalDanger,
  ApprovalNotFoundError,
  ApprovalRequest,
  type ApprovalStatus,
  ApprovalUnusableError,
  type ApprovalUnusableReason,
} from './entities/agent-approvals/approval-request';
export {
  AgentApprovalNamespace,
  type ApprovalScreenshot,
} from './entities/agent-approvals/namespace';
export {
  AgentMailMessage,
  type AgentMailReplyOptions,
  type AgentMailSendResult,
} from './entities/agent-mailbox/message';
export type {
  AgentMailArrival,
  AgentMailCapUse,
  AgentMailExpectation,
  AgentMailPage,
  AgentMailSendCaps,
  AgentMailSendOptions,
} from './entities/agent-mailbox/namespace';
export {
  AgentMailQueued,
  QueuedSendInProgressError,
} from './entities/agent-mailbox/queued';
export { AgentMailSnapshot } from './entities/agent-mailbox/snapshot';
export {
  type AgentActivity,
  type AgentActivityOptions,
  AgentInvocation,
} from './entities/agent-sessions/activity';
export type {
  AgentSessionNotificationKind,
  AgentSessionNotificationSettings,
  AgentSessionUpdate,
  AgentSessionUpdates,
  ArchiveCause,
  AutoArchiveOverrides,
  FoldedAgentSessionLog,
  LinkedTask,
  PendingToolApproval,
  SessionAutoArchive,
} from './entities/agent-sessions/agent-session';
export type { CodeResult } from './entities/agent-sessions/code-execution';
export {
  AgentConversation,
  ConversationTurn,
} from './entities/agent-sessions/conversation';
export type {
  SessionOrigin,
  SessionOriginCaller,
  SessionOriginLineage,
  SessionOriginRoot,
} from './entities/agent-sessions/origin';
export type {
  CreateReviewOptions,
  ReviewCalendarDraft,
  ReviewDraft,
  ReviewEmailDraft,
} from './entities/agent-sessions/review';
export { ReviewItem, SessionReview } from './entities/agent-sessions/review';
export { ToolApproval } from './entities/agent-sessions/tool-approval';
export type { SessionView } from './entities/agent-sessions/view';
export {
  Agent,
  type AgentApps,
  type AgentOptions,
  type AgentPatch,
} from './entities/agents/agent';
export type {
  ConversationDefault,
  ConversationDefaults,
} from './entities/agents/conversation-defaults';
export type { CodingAgent } from './entities/agents/namespace';
export { UserApiKey } from './entities/api-keys/api-key';
export type { CreateUserApiKeyOptions } from './entities/api-keys/namespace';
export {
  Artifact,
  type ArtifactFile,
  type ArtifactFiles,
  type ArtifactPageOptions,
  type ArtifactPropDeclaration,
  type ArtifactScene,
  type ArtifactVersion,
  type ArtifactVersionSummary,
} from './entities/artifacts/artifact';
export { StaticAudio } from './entities/audio/audio';
export {
  AudioNamespace,
  type UploadAudioOptions,
} from './entities/audio/namespace';
export {
  Bot,
  type BotOwner,
  type BotWebhook,
  type CreateBotOptions,
  type UpdateBotOptions,
} from './entities/bots/bot';
export { BotToken } from './entities/bots/token';
export {
  Canvas,
  type CanvasApplyOptions,
  type CanvasApplyResult,
  type CanvasBounds,
  type CanvasEditOptions,
  CanvasEditRejectedError,
  type CanvasEditResult,
  CanvasRenderImage,
  type CanvasRenderObject,
  type CanvasRenderOptions,
  CanvasRevisionConflictError,
  type CanvasScene,
  type CanvasSceneItem,
  type CanvasSceneOptions,
  type CanvasTextLayout,
  type CanvasUnavailable,
} from './entities/canvases/canvas';
export { ChannelAccessRequest } from './entities/channels/access-request';
export { ChannelActivity } from './entities/channels/activity';
export type {
  MessageContext,
  MessageContextOptions,
  ReplyContext,
} from './entities/channels/message';
export { ChannelPicture } from './entities/channels/picture';
export { ChatGeneration, ChatMessage } from './entities/chats/generation';
export type {
  ConnectedAppKind,
  ConnectedToolResult,
} from './entities/connected-apps/connected-app';
export type {
  ConnectorAction,
  ConnectorInspection,
} from './entities/connected-apps/connector';
export type { ConnectMcpServerResponse } from './entities/connected-apps/namespace';
export {
  CrmPipeline,
  PipelineColumn,
  PipelineRow,
  type PipelineStageRequirement,
  PipelineTable,
  PipelineView,
} from './entities/crm/pipeline';
export {
  type CompanyImport,
  PipelineEntry,
  type PipelineField,
  type PipelineFieldChange,
  type PipelineFieldInput,
  type PipelineFieldInputs,
  type PipelineFieldTotal,
  type PipelineFieldValue,
  type PipelineImport,
  type PipelineImportSkip,
  type PipelineOptionCounts,
  type PipelineRecordInput,
} from './entities/crm/pipeline-entry';
export type {
  DatabaseQueryOptions,
  DatabaseQueryResult,
  DatabaseReadOptions,
  QueryColumn,
  QueryResultSet,
  QueryStatement,
  QueryTableVersion,
} from './entities/databases/query';
export {
  SAVED_QUERY_CHART_MODES,
  SAVED_QUERY_HEIGHT_RANGE,
  SAVED_QUERY_MAX_SERIES,
  SavedQuery,
  type SavedQueryChart,
  type SavedQueryChartMode,
  type SavedQueryDisplay,
  type SavedQueryDisplayMode,
  type SavedQueryView,
  type SaveQueryOptions,
} from './entities/databases/saved-query';
export {
  type DocumentEditOptions,
  DocumentEditRefusedError,
  type DocumentEditResult,
  EditOutcomeUnknownError,
} from './entities/documents/ai-edit';
export { DocumentAnchor } from './entities/documents/anchor';
export {
  DocumentChangedError,
  type DocumentMarkdown,
  type DocumentMarkdownWritten,
  type SetContentOptions,
} from './entities/documents/markdown';
export type { FileContent, SkillListing } from './entities/documents/namespace';
export type {
  PresentationRender,
  PresentationRenderImage,
} from './entities/documents/office-files';
export {
  CommentQuoteNotPlacedError,
  type TextComment,
  type TextCommentOptions,
} from './entities/documents/text-comment';
export { DocumentVersion } from './entities/documents/version';
export {
  DraftAttachment,
  type DraftOptions,
  type DraftSendOptions,
  EmailDraft,
} from './entities/email/draft';
export { EmailFilter, type EmailFilterOptions } from './entities/email/filter';
export { EntityMention } from './entities/entity-mentions/mention';
export {
  ExternalChat,
  type ExternalChatContent,
} from './entities/external-chat/chat';
export { ExternalChatMessage } from './entities/external-chat/message';
export { ExternalChatParticipant } from './entities/external-chat/participant';
export { ExternalChatSend } from './entities/external-chat/send';
export { ExternalChatUpload } from './entities/external-chat/upload';
export {
  GithubPullRequest,
  PullRequestChangeset,
  pullRequestCard,
} from './entities/github-pull-requests/pull-request';
export { Harness } from './entities/harnesses/harness';
export { DevicePairing, HarnessPairing } from './entities/harnesses/pairing';
export { GeneratedImage, StaticImage } from './entities/images/image';
export type {
  GenerateImageAspectRatio,
  GenerateImageOptions,
  UploadImageOptions,
} from './entities/images/namespace';
export {
  Initiative,
  type InitiativeActivityEntry,
  type InitiativeOptions,
} from './entities/initiatives/initiative';
export type {
  InitiativeListing,
  InitiativeListOptions,
  InitiativePriority,
  InitiativeStatus,
  InitiativeSummary,
} from './entities/initiatives/namespace';
export {
  MeNamespace,
  type UpdateAgentProfileOptions,
  type UpdateMeOptions,
  type UploadProfilePictureOptions,
} from './entities/me/namespace';
export { Meeting } from './entities/meetings/meeting';
export type {
  ExplicitMemory,
  MemoryEdit,
} from './entities/memory/namespace';
export type {
  TimelineOptions,
  TimelinePage,
} from './entities/messages/thread';
export { type MessageParent, MessageThread } from './entities/messages/thread';
export {
  type CredentialNeed,
  CredentialRequest,
  type CredentialRequestStatus,
} from './entities/passwords/credential-request';
export type {
  AgentAccessRequest,
  AgentAttribution,
  AgentRun,
  AgentWake,
  CredentialUse,
  DisclosedSecret,
  FetchedCredential,
  SecretSelector,
  VaultItemKind,
  VaultRefusalCode,
  VerificationCode,
} from './entities/passwords/item';
export { PasswordItem } from './entities/passwords/item';
export {
  type AgentRunVault,
  AgentVault,
  PasswordNamespace,
} from './entities/passwords/namespace';
export type { EntityReference } from './entities/reference';
export type { ReferralLink } from './entities/referrals/namespace';
export type {
  RoutineApp,
  RoutineEventFilter,
  RoutineEventFilterDetail,
  RoutineTriggerDetail,
  RoutineTriggerOptions,
  SingleRoutineTrigger,
  SingleRoutineTriggerDetail,
  SubRoutineOptions,
} from './entities/routines/routine';
export {
  Routine,
  RoutineExecution,
  type RoutineOptions,
} from './entities/routines/routine';
export { RoutineSuggestion } from './entities/routines/suggestion';
export {
  SavedView,
  type SavedViewConfig,
} from './entities/saved-views/saved-view';
export type { SearchOn, SearchOpts } from './entities/search/options';
export type {
  SearchOptions,
  SearchPage,
  SearchPageOptions,
  SearchResult,
  SearchType,
} from './entities/search/types';
export { AccessRequest, EntityAccess } from './entities/sharing/access';
export type { SharePermissionOptions } from './entities/sharing/permissions';
export {
  RevisionConflictError,
  Spreadsheet,
  type SpreadsheetCalculateOptions,
  type SpreadsheetCalculation,
  type SpreadsheetEdited,
  type SpreadsheetEditOptions,
  type SpreadsheetRead,
  type SpreadsheetReadOptions,
  type SpreadsheetSheet,
} from './entities/spreadsheets/spreadsheet';
export type {
  SuggestionInput,
  SuggestionsReview,
  SuggestionTopic,
  SuggestionTopicInput,
  SuggestionTopicReason,
  SuggestionTopicReasonInput,
} from './entities/suggestions/namespace';
export {
  Suggestion,
  type SuggestionChanges,
  type SuggestionItem,
  type SuggestionWriteOutcome,
} from './entities/suggestions/suggestion';
export {
  type CreateTaskTemplateOptions,
  TaskTemplate,
  type TaskTemplateProperty,
  type UpdateTaskTemplateOptions,
} from './entities/task-templates/task-template';
export type {
  TaskPriority,
  TaskStatus,
  TaskSummary,
} from './entities/tasks/task';
export { TeamInvite } from './entities/teams/invite';
export {
  NotTimeEntryAuthorError,
  TimerOverLimitError,
} from './entities/time/errors';
export {
  type LogSessionOptions,
  type MoveSessionOptions,
  PlannedSession,
  type PlannedSessionRange,
  type PlannedSessionRangeOptions,
  type PlannedSessionsOptions,
  type PlanTimeOptions,
} from './entities/time/planned-session';
export type {
  TimeExport,
  TimeGroup,
  TimeGrouping,
  TimePeriodOptions,
  TimeScopeOptions,
  TimeSummary,
  TimeSummaryOptions,
  TimeTotal,
  TimeTotalKey,
} from './entities/time/report';
export type {
  LogTimeOptions,
  StartTimerOptions,
  TimeEntriesOptions,
  TimerStart,
} from './entities/time/task-time';
export {
  TimeEntry,
  type TimeEntryChanges,
} from './entities/time/time-entry';
export { type StopTimerOptions, Timer } from './entities/time/timer';
export type {
  ContactListKey,
  ListMembersOptions,
} from './entities/users/namespace';
export {
  ExternalProfilePicture,
  type ProfilePicture,
} from './entities/users/profile-picture';
export type { ActivityReport } from './entities/users/user';
export type {
  WebFetchOptions,
  WebFetchResponse,
  WebSearchOptions,
  WebSearchResult,
  WebSearchTopic,
} from './entities/web/namespace';
export { WhatsAppAccount } from './entities/whatsapp/account';
export {
  WhatsAppChat,
  type WhatsAppCommunity,
} from './entities/whatsapp/chat';
export type {
  WorkspaceEntry,
  WorkspaceFilters,
  WorkspaceItem,
  WorkspaceListOptions,
  WorkspacePage,
  WorkspacePageOptions,
  WorkspaceTag,
  WorkspaceType,
} from './entities/workspace/types';
