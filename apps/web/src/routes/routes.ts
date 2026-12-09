import { AGENT_SCREEN_ROUTE_ID } from '@app/features/agent-screen/core/route';
import {
  AGENTS_ARCHIVE_ROUTE_ID,
  AGENTS_ARCHIVE_VIEW_ID,
} from '@app/features/agents-view/archive-navigation';
import { agentsRouteSegments } from '@app/features/agents-view/core/route';
import { agentDetailSearch } from '@app/features/block-agent/agent-route';
import {
  databaseDetailSearch,
  withDatabaseLinkParams,
} from '@app/features/block-database/database-route';
import { SPREADSHEET_COMMENT_PARAMS } from '@app/features/block-spreadsheet/core/spreadsheet-comments';
import { wordDetailSearch } from '@app/features/block-write/word-route';
import {
  CALENDAR_ROUTE_ID,
  CALENDAR_SEARCH_NAMESPACE,
  calendarPeriodParams,
  calendarPeriodPath,
} from '@app/features/calendar-view/calendar-url';
import { CALENDAR_VIEW_ID } from '@app/features/calendar-view/types';
import { changesSearch } from '@app/features/changes/changes-search';
import { mobileSearchRouteStateSchema } from '@app/features/command/mobile/mobile-search-route-state';
import {
  CRM_RETIRED_DATABASES_ROUTE_IDS,
  crmItemBlockType,
  crmItemParams,
  crmItemStateSchema,
  crmPipelineParams,
  crmPipelineReference,
  crmRecordClaim,
  crmRecordFileItemParams,
  crmRecordItemParams,
  crmRecordParams,
  crmRecordReference,
  crmRecordTrailSchema,
  crmRetiredDatabaseParams,
  crmRetiredRecordDatabasesParams,
  crmViewReference,
} from '@app/features/crm/crm-route';
import { driveDetailTrailSchema } from '@app/features/drive-view/primitives/drive-detail-trail';
import {
  DRIVE_DETAIL_TYPES,
  DRIVE_DOCUMENT_TYPES,
  driveDocumentBlockType,
} from '@app/features/drive-view/primitives/drive-route-schema';
import { URL_PARAMS as EMAIL_URL_PARAMS } from '@app/features/email-thread/core/location';
import {
  HOME_PREVIEW_SEARCH_NAMESPACES,
  homeBaseBlockType,
  homePreviewRouteParams,
} from '@app/features/home/home-route-schema';
import { parseProjectRoute } from '@app/features/projects/core/route';
import { reviewsTabSearch } from '@app/features/reviews-view/reviews-tab-search';
import {
  ROUTINE_CREATE_ROUTE_ID,
  ROUTINE_DETAIL_ROUTE_ID,
  ROUTINES_ROUTE_ID,
  routineListSearch,
} from '@app/features/routines/routine-navigation';
import { bookingLinksSearch } from '@app/features/scheduling/booking-links-search';
import { forYouSearch } from '@app/features/suggestions/for-you-search';
import { projectDetailSearch } from '@app/features/tasks-view/project-detail-search';
import {
  defineRoute,
  type Entry,
  parsePaneSearch,
  routeParams,
  type SplitReference,
  type SplitRouteInfo,
} from '@app/lib/split-router';
import { callDetailSearch } from '@block-call/call-route';
import { URL_PARAMS as CALL_URL_PARAMS } from '@block-call/constants';
import { URL_PARAMS as CHANNEL_URL_PARAMS } from '@block-channel/constants';
import { URL_PARAMS as MARKDOWN_URL_PARAMS } from '@block-md/constants';
import { markdownDetailSearch } from '@block-md/markdown-route';
import { URL_PARAMS as PDF_URL_PARAMS } from '@block-pdf/constants';
import { pdfDetailSearch } from '@block-pdf/pdf-route';
import { decodeLegacyPair } from '@components/app/split-layout/split-router/legacy-route';
import { uuidRouteReference } from '@components/app/split-layout/split-router/mention-links';
import { DEV_MODE_ENV, LOCAL_ONLY } from '@core/constant/featureFlags';
import {
  settingsSlugToTab,
  settingsTabToSlug,
} from '@core/constant/settingsTabsConfig';
import { COMMENT_LINK_PARAM } from '@core/messages/comment-link';
import { z } from 'zod';
import { APP_ROUTE_ID, NOT_FOUND_ROUTE_ID } from './app-route';

export const EMAIL_SIGNUP_CALLBACK_PATH = '/email-signup-callback';
export const INBOX_LINK_CALLBACK_PATH = '/inbox-link-callback';

// Pages outside the split layout. They keep the whole query.

export const baseRoute = defineRoute({
  id: 'base',
  path: '',
  externalSearch: '*',
});

export const publicBookingRoute = defineRoute({
  id: 'public-booking',
  path: 'book/:profile/:slug?',
  externalSearch: '*',
});

/** A form's respond page, outside the split layout so public forms skip login. */
export const formRespondRoute = defineRoute({
  id: 'form-respond',
  path: 'form/:formId/respond',
  externalSearch: '*',
});

export const bookingReceiptRoute = defineRoute({
  id: 'booking-receipt',
  path: 'booking/:id',
  externalSearch: '*',
});

export const meetRoute = defineRoute({
  id: 'meet',
  path: 'meet/*path',
  externalSearch: '*',
});

export const taskSlugRoute = defineRoute({
  id: 'task-slug',
  path: 'task-slug/:taskSlug',
  externalSearch: '*',
});

export const signupRoute = defineRoute({
  id: 'signup',
  path: 'signup',
  externalSearch: '*',
});

/** Signup for an AI agent: Google or email only, then its SDK token. */
export const agentSignupRoute = defineRoute({
  id: 'agent-signup',
  path: 'signup/agent',
  externalSearch: '*',
});

/** A new agent's SDK token and first steps, as a markdown page. */
export const agentSetupRoute = defineRoute({
  id: 'agent-setup',
  path: 'agent-setup',
  externalSearch: '*',
});

/** Confirms an agent saved its token, then opens the app. */
export const agentSetupDoneRoute = defineRoute({
  id: 'agent-setup-done',
  path: 'agent-setup/done',
  externalSearch: '*',
});

/** The one-time link in an account manager approval message. */
export const accountManagerRoute = defineRoute({
  id: 'account-manager',
  path: 'account-manager/:grantId',
  params: z.object({ grantId: z.string().uuid() }),
  externalSearch: '*',
});

export const emailSignupCallbackRoute = defineRoute({
  id: 'email-signup-callback',
  path: EMAIL_SIGNUP_CALLBACK_PATH,
  externalSearch: '*',
});

export const inboxLinkCallbackRoute = defineRoute({
  id: 'inbox-link-callback',
  path: INBOX_LINK_CALLBACK_PATH,
  externalSearch: '*',
});

export const loginPopupSuccessRoute = defineRoute({
  id: 'login-popup-success',
  path: 'login/popup/success',
  externalSearch: '*',
});

/**
 * GitHub's connect step: starts the Macro GitHub account link, which is
 * GitHub's connection, then returns to Settings → Integrations. Registered
 * with the sign-in pages so `:documentType/:documentId` never claims it.
 */
export const githubConnectRoute = defineRoute({
  id: 'github-connect',
  path: 'connect/github',
  externalSearch: '*',
});

/**
 * Where the connector service sends the browser back after consent: the one
 * redirect URI registered for Macro's client. Its query is the OAuth
 * response, taken out of the address bar at startup.
 */
export const connectorCallbackRoute = defineRoute({
  id: 'connector-callback',
  path: 'connectors/callback',
  externalSearch: '*',
});

export const loginRoute = defineRoute({
  id: 'login',
  path: 'login',
  externalSearch: '*',
});

export const welcomeRoute = defineRoute({
  id: 'welcome',
  path: 'welcome',
  externalSearch: '*',
});

/**
 * The retired phone email capture. Phones now sign up like desktop, so old
 * links forward to /signup with their query.
 */
export const mobileEmailSignupRoute = defineRoute({
  id: 'mobile-email-signup',
  path: 'mobile-email-signup',
  externalSearch: '*',
});

export const onboardingRoute = defineRoute({
  id: 'onboarding',
  path: 'onboarding',
  externalSearch: '*',
});

/** A personal GTM invite link (`?token=`): welcome page, then signup. */
export const inviteRoute = defineRoute({
  id: 'invite',
  path: 'invite',
  externalSearch: '*',
});

/** Macro staff only: create and track GTM invite links. */
export const internalInviteLinksRoute = defineRoute({
  id: 'internal-invite-links',
  path: 'internal/invite-links',
  externalSearch: '*',
});

/** Macro staff only: set the status banner every user sees. */
export const internalSystemStatusRoute = defineRoute({
  id: 'internal-system-status',
  path: 'internal/status',
  externalSearch: '*',
});

export const teamInviteRoute = defineRoute({
  id: 'team-invite',
  path: 'team-invite',
  externalSearch: '*',
});

export const channelInviteRoute = defineRoute({
  id: 'channel-invite',
  path: 'channel-invite',
  externalSearch: '*',
});

/** Sign-in, onboarding, invite, and handoff pages, without the app's chrome. */
export const authRoute = defineRoute({ id: 'auth' });

/** Booking pages a visitor opens from a shared link, in the focused shell. */
export const publicRoute = defineRoute({ id: 'public' });

/** The split layout; its children are the pane routes. */
export const appRoute = defineRoute({ id: APP_ROUTE_ID });

// Pane routes.

/**
 * Agents may open this route for the person who prompted them
 * (`macro.ui.open`). Routes are closed to agents unless they say this; keep
 * routes with side effects (calls, auth and OAuth callbacks, composing mail,
 * credential settings, debug views) closed.
 */
const OPEN_TO_AGENTS = {
  navigableByAgent: true,
} as const satisfies SplitRouteInfo;

/** Legacy `type/id` links agents may open: items, never components or settings. */
const LEGACY_TYPES_OPEN_TO_AGENTS = [
  'md',
  'pdf',
  'code',
  'image',
  'canvas',
  'spreadsheet',
  'pptx',
  'psd',
  'fig',
  'artifact',
  'ai',
  'write',
  'csv',
  'snippet',
  'skill',
  'video',
  'unknown',
  'task',
  'database',
  'chat',
  'channel',
  'project',
  'initiative',
  // Not `email`: `/email/new` becomes the mail composer. Threads open at
  // `/mail/<id>`, which is what links to them use.
  'contact',
  'company',
  'routine',
  'automation',
  'pr',
  'call',
  'agent',
] as const;

export const driveCallRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'drive-call',
  path: 'call/:callId',
  params: z.object({ callId: z.string().min(1) }),
  search: [callDetailSearch.namespace],
  remountKey: ({ callId }) => callId,
  claim: ({ callId }) => ({ namespace: 'block', id: `call:${callId}` }),
  toReference: ({ callId }) => uuidRouteReference(callId, 'call'),
});

const driveDocumentParams = z.object({
  documentType: z.enum(DRIVE_DETAIL_TYPES),
  documentId: z.string().min(1),
});

const documentRemountKey = ({
  documentType,
  documentId,
}: z.infer<typeof driveDocumentParams>) =>
  `${driveDocumentBlockType(documentType)}:${documentId}`;

export const driveRootDocumentRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'drive-document',
  search: [
    markdownDetailSearch.namespace,
    pdfDetailSearch.namespace,
    wordDetailSearch.namespace,
    databaseDetailSearch.namespace,
  ],
  path: ':documentType/:documentId',
  params: driveDocumentParams,
  state: driveDetailTrailSchema,
  remountKey: documentRemountKey,
  claim: ({ documentType, documentId }) => ({
    namespace: 'block',
    id: `${driveDocumentBlockType(documentType)}:${documentId}`,
  }),
  toReference: ({ documentId, documentType }, query) =>
    withDatabaseLinkParams(uuidRouteReference(documentId, documentType), query),
});

export const driveFolderDocumentRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'drive-folder-document',
  search: [
    markdownDetailSearch.namespace,
    pdfDetailSearch.namespace,
    wordDetailSearch.namespace,
    databaseDetailSearch.namespace,
  ],
  path: ':documentType/:documentId',
  params: driveDocumentParams,
  state: driveDetailTrailSchema,
  remountKey: documentRemountKey,
  claim: ({ documentType, documentId }) => ({
    namespace: 'block',
    id: `${driveDocumentBlockType(documentType)}:${documentId}`,
  }),
  toReference: ({ documentId, documentType }, query) =>
    withDatabaseLinkParams(uuidRouteReference(documentId, documentType), query),
});

export const driveTabDocumentRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'drive-tab-document',
  search: [
    markdownDetailSearch.namespace,
    pdfDetailSearch.namespace,
    wordDetailSearch.namespace,
    databaseDetailSearch.namespace,
  ],
  path: ':documentType/:documentId',
  params: driveDocumentParams,
  state: driveDetailTrailSchema,
  remountKey: documentRemountKey,
  claim: ({ documentType, documentId }) => ({
    namespace: 'block',
    id: `${driveDocumentBlockType(documentType)}:${documentId}`,
  }),
  toReference: ({ documentId, documentType }, query) =>
    withDatabaseLinkParams(uuidRouteReference(documentId, documentType), query),
});

export const driveFolderRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'drive-folder',
  path: 'folder/:folderId?',
  params: z
    .object({ folderId: z.string().min(1).optional() })
    .transform(({ folderId }) => ({
      view: 'folder' as const,
      folderId,
    })),
  state: driveDetailTrailSchema,
});

export const driveTabRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'drive-tab',
  path: ':tab',
  aliases: ['tab/:tab'],
  params: z.object({ tab: z.enum(['recent', 'shared', 'starred', 'trash']) }),
  state: driveDetailTrailSchema,
});

export const driveSplitRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'drive',
  path: 'drive',
  aliases: ['drive/owned', 'drive/tab/owned'],
  search: ['drive'],
  state: driveDetailTrailSchema,
  externalSearch: (entry: Readonly<Entry>) => {
    const type = routeParams(entry.location.route).documentType;
    if (
      type === 'md' ||
      type === 'task' ||
      type === 'snippet' ||
      type === 'skill'
    ) {
      return Object.values(MARKDOWN_URL_PARAMS);
    }
    if (type === 'pdf') return Object.values(PDF_URL_PARAMS);
    if (type === 'spreadsheet')
      return Object.values(SPREADSHEET_COMMENT_PARAMS);
    if (typeof routeParams(entry.location.route).callId === 'string')
      return [CALL_URL_PARAMS.transcriptId, CALL_URL_PARAMS.messageId];
    return [];
  },
});

export const settingsRoute = defineRoute({
  id: 'settings',
  path: 'settings/:tab?/:teamId?',
  params: z
    .object({
      tab: z
        .string()
        .refine((tab) => settingsSlugToTab(tab) !== undefined)
        .default(settingsTabToSlug('Account')),
      teamId: z.string().uuid().optional(),
    })
    .refine(({ tab, teamId }) => !teamId || tab === 'team-members'),
  claim: () => ({ namespace: 'component', id: 'settings' }),
  externalSearch: ['pair', 'createAgent'],
});

// The Agents list and its conversations share one workspace mount, so picking
// a conversation swaps the pane beside the sidebar instead of rebuilding both.
const AGENTS_WORKSPACE_MOUNT = 'agents-workspace';

export const agentsArchiveRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: AGENTS_ARCHIVE_ROUTE_ID,
  path: 'agents/archive',
  mountKey: AGENTS_WORKSPACE_MOUNT,
  search: '*' as const,
  claim: () => ({ namespace: 'component', id: AGENTS_ARCHIVE_VIEW_ID }),
});
export const agentsRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'agents',
  path: 'agents/:id',
  params: z.object({ id: z.string() }),
  mountKey: AGENTS_WORKSPACE_MOUNT,
  claim: ({ id }) => ({ namespace: 'agent', id }),
  search: [changesSearch.namespace, agentDetailSearch.namespace],
  toReference: ({ id }) => uuidRouteReference(id, 'agent'),
});

export const codersRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'coders',
  path: 'coders/:id',
  params: z.object({ id: z.string() }),
  mountKey: AGENTS_WORKSPACE_MOUNT,
  claim: ({ id }) => ({ namespace: 'agent', id }),
  search: [changesSearch.namespace, agentDetailSearch.namespace],
  toReference: ({ id }) => uuidRouteReference(id, 'agent'),
});

export const agentChatsRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'agent-chats',
  path: 'agents/chat/:id',
  aliases: ['agent-chats/:id'],
  params: z.object({ id: z.string() }),
  mountKey: AGENTS_WORKSPACE_MOUNT,
  claim: ({ id }) => ({ namespace: 'chat', id }),
  search: [changesSearch.namespace],
  toReference: ({ id }) => uuidRouteReference(id, 'chat'),
});

/** The Agents workspace with an agent's direct message beside its sidebar. */
export const agentDmsRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'agent-dms',
  path: 'agents/dm/:id',
  params: z.object({ id: z.string() }),
  mountKey: AGENTS_WORKSPACE_MOUNT,
  claim: ({ id }) => ({ namespace: 'block', id: `channel:${id}` }),
  toReference: ({ id }) => uuidRouteReference(id, 'channel'),
});

export const channelDetailRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'channels-channel',
  path: ':channelId',
  params: z.object({ channelId: z.string().min(1) }),
  externalSearch: ['channel_message_id', 'channel_thread_id'],
  remountKey: ({ channelId }) => channelId,
  claim: ({ channelId }) => ({
    namespace: 'block',
    id: `channel:${channelId}`,
  }),
  toReference: ({ channelId }) => uuidRouteReference(channelId, 'channel'),
});

export const channelsSplitRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-channels',
  path: 'channels',
  search: '*' as const,
});

/** The Calendar view inline in Home, at the Calendar route's own period path and search. */
export const homeCalendarRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'home-calendar',
  path: 'calendar/:period',
  params: calendarPeriodParams,
  serializeParams: ({ period }) => ({ period: calendarPeriodPath(period) }),
  search: [CALENDAR_SEARCH_NAMESPACE],
});

export const homeChannelRoute = defineRoute({
  ...channelDetailRoute,
  id: 'home-channel',
  path: 'channel/:channelId',
});

/** The URL keys a document block reads its location from, by block type. */
function documentLocationKeys(type: unknown): string[] {
  if (
    type === 'md' ||
    type === 'task' ||
    type === 'snippet' ||
    type === 'skill'
  )
    return Object.values(MARKDOWN_URL_PARAMS);
  if (type === 'pdf') return Object.values(PDF_URL_PARAMS);
  return type === 'spreadsheet' ? [MARKDOWN_URL_PARAMS.commentId] : [];
}

export const homeDocumentRoute = defineRoute({
  ...driveRootDocumentRoute,
  id: 'home-document',
  // Home previews databases and forms as blocks under `home-preview`.
  params: z.object({
    documentType: z.enum(DRIVE_DOCUMENT_TYPES),
    documentId: z.string().min(1),
  }),
  externalSearch: (entry: Readonly<Entry>) =>
    documentLocationKeys(routeParams(entry.location.route).documentType),
  remountKey: ({ documentType, documentId }) =>
    `${homeBaseBlockType(documentType)}:${documentId}`,
});

export const homePreviewRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'home-preview',
  path: ':blockType/:previewId',
  params: homePreviewRouteParams,
  search: HOME_PREVIEW_SEARCH_NAMESPACES,
  // Blocks read their own location keys from the URL, as they do in Drive.
  externalSearch: (entry: Readonly<Entry>) => {
    const type = routeParams(entry.location.route).blockType;
    if (type === 'channel') return Object.values(CHANNEL_URL_PARAMS);
    if (type === 'email') return Object.values(EMAIL_URL_PARAMS);
    return documentLocationKeys(type);
  },
  remountKey: ({ blockType, previewId }) =>
    `${homeBaseBlockType(blockType)}:${previewId}`,
  claim: ({ blockType, previewId }) => ({
    namespace: blockType === 'agent' ? 'agent' : 'block',
    id:
      blockType === 'agent'
        ? previewId
        : `${homeBaseBlockType(blockType)}:${previewId}`,
  }),
  toReference: ({ previewId, blockType }) =>
    blockType === 'pr'
      ? { type: 'pr', id: previewId }
      : uuidRouteReference(previewId, blockType),
});

export const homeSplitRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-home',
  path: 'home',
  search: '*' as const,
});

export const recentRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-recent',
  path: 'recent',
  search: '*' as const,
  claim: () => ({ namespace: 'component', id: 'recent' }),
});

export const forYouRoute = defineRoute({
  id: 'view-for-you',
  path: 'for-you',
  search: [forYouSearch.namespace],
  claim: () => ({ namespace: 'component', id: 'for-you' }),
});

export const passwordsRoute = defineRoute({
  id: 'view-passwords',
  path: 'passwords',
  claim: () => ({ namespace: 'component', id: 'passwords' }),
});

export const activityRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-activity',
  path: 'activity',
  search: '*' as const,
  claim: () => ({ namespace: 'component', id: 'activity' }),
});

export const notificationsRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-notifications',
  path: 'notifications',
  search: '*' as const,
  claim: () => ({ namespace: 'component', id: 'notifications' }),
});

/** The Calendar view inline in Notifications, at the Calendar route's own period path and search. */
export const notificationsCalendarRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'notifications-calendar',
  path: 'calendar/:period',
  params: calendarPeriodParams,
  serializeParams: ({ period }) => ({ period: calendarPeriodPath(period) }),
  search: [CALENDAR_SEARCH_NAMESPACE],
});

export const routinesRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: ROUTINES_ROUTE_ID,
  path: 'routines',
  mountKey: AGENTS_WORKSPACE_MOUNT,
  search: [routineListSearch.namespace],
  claim: () => ({ namespace: 'component', id: 'routines' }),
});

export const routineCreateRoute = defineRoute({
  id: ROUTINE_CREATE_ROUTE_ID,
  path: 'routines/new',
  aliases: ['routine/new', 'automation/new'],
  claim: () => ({ namespace: 'component', id: 'routines' }),
});

export const routineDetailRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: ROUTINE_DETAIL_ROUTE_ID,
  path: 'routines/:routineId',
  aliases: ['routine/:routineId', 'automation/:routineId'],
  params: z.object({ routineId: z.string().min(1) }),
  remountKey: ({ routineId }) => routineId,
  claim: ({ routineId }) => ({ namespace: 'routine', id: routineId }),
  toReference: ({ routineId }) => uuidRouteReference(routineId, 'routine'),
});

export const agentsViewRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-agents',
  path: 'agents',
  mountKey: AGENTS_WORKSPACE_MOUNT,
  search: '*' as const,
  externalSearch: ['createAgent'],
  claim: () => ({ namespace: 'component', id: 'agents' }),
});

/** A new email, composed beside the list on desktop. */
export const emailComposeRoute = defineRoute({
  id: 'mail-compose',
  path: 'new',
  // Each open is a fresh composer, even in a Mail view already composing.
  remountKey: (_params, { entryId }) => entryId,
});

export const emailThreadRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'mail-thread',
  path: ':threadId',
  params: z.object({ threadId: z.string().min(1) }),
  externalSearch: ['email_message_id'],
  remountKey: ({ threadId }) => threadId,
  claim: ({ threadId }) => ({
    namespace: 'block',
    id: `email:${threadId}`,
  }),
  toReference: ({ threadId }) => uuidRouteReference(threadId, 'email'),
});

export const emailSplitRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-mail',
  path: 'mail',
  search: '*' as const,
});

export const taskDetailRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'tasks-task',
  path: ':taskId',
  params: z.object({ taskId: z.string().min(1) }),
  remountKey: ({ taskId }) => taskId,
  claim: ({ taskId }) => ({
    namespace: 'block',
    id: `md:${taskId}`,
  }),
  toReference: ({ taskId }) => uuidRouteReference(taskId, 'task'),
  externalSearch: Object.values(MARKDOWN_URL_PARAMS),
});

export const projectTaskRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'tasks-project-task',
  path: 'task/:taskId',
  params: z.object({ taskId: z.string().min(1) }),
  remountKey: ({ taskId }) => taskId,
  claim: ({ taskId }) => ({ namespace: 'block', id: `md:${taskId}` }),
  toReference: ({ taskId }) => uuidRouteReference(taskId, 'task'),
  externalSearch: Object.values(MARKDOWN_URL_PARAMS),
});

/** A link to a project's discussion message mentions the project at that message. */
function projectReference(
  projectId: string,
  discussionId: string | undefined
): SplitReference | undefined {
  const reference = uuidRouteReference(projectId, 'initiative');
  const commentId = z.guid().safeParse(discussionId).data;
  if (!reference || !commentId) return reference;
  return { ...reference, params: { [COMMENT_LINK_PARAM]: commentId } };
}

export const projectDetailRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'tasks-project',
  path: 'projects/:projectId/:section',
  params: z.object({
    projectId: z.string().uuid(),
    section: z.enum(['overview', 'tasks', 'files', 'time']),
  }),
  remountKey: ({ projectId }) => projectId,
  claim: ({ projectId }) => ({
    namespace: 'block',
    id: `initiative:${projectId}`,
  }),
  toReference: ({ projectId }, query) =>
    projectReference(
      projectId,
      parsePaneSearch(query.toString())[0]?.[projectDetailSearch.namespace]
        ?.discussionId?.[0]
    ),
});

export const tasksProjectsRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'tasks-projects',
  path: 'projects',
  params: z.object({}).transform(() => ({ projectsTab: 'projects' as const })),
});

/** Time across projects: the viewer's week, or their team's. */
export const tasksTimeRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'tasks-time',
  path: 'time/:timeView',
  params: z.object({ timeView: z.enum(['week', 'team']) }),
});

/** A task opened from My week or Team, shown in their place. */
export const tasksTimeTaskRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'tasks-time-task',
  path: 'task/:taskId',
  params: z.object({ taskId: z.string().min(1) }),
  remountKey: ({ taskId }) => taskId,
  claim: ({ taskId }) => ({ namespace: 'block', id: `md:${taskId}` }),
  toReference: ({ taskId }) => uuidRouteReference(taskId, 'task'),
  externalSearch: Object.values(MARKDOWN_URL_PARAMS),
});

export const tasksSplitRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-tasks',
  path: 'tasks',
  search: '*' as const,
});

export const reviewsPrRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'reviews-pr',
  path: 'pr/:foreignEntityId',
  params: z.object({ foreignEntityId: z.string().min(1) }),
  remountKey: ({ foreignEntityId }) => foreignEntityId,
  claim: ({ foreignEntityId }) => ({
    namespace: 'block',
    id: `pr:${foreignEntityId}`,
  }),
  search: [changesSearch.namespace],
  toReference: ({ foreignEntityId }) => ({ type: 'pr', id: foreignEntityId }),
});

export const reviewsSplitRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-reviews',
  path: 'reviews',
  search: [reviewsTabSearch.namespace],
});

/** A shareable external chat (any provider) in External's main pane, with no channel or legacy block. */
export const externalChatRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'external-chat',
  path: 'chat/:chatId',
  params: z.object({ chatId: z.string().uuid() }),
  remountKey: ({ chatId }) => chatId,
  claim: ({ chatId }) => ({ namespace: 'external-chat', id: chatId }),
});

/** External: outside messaging accounts (WhatsApp) linked into Macro. */
export const externalRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-external',
  path: 'external',
  // A WhatsApp pairing handed off to Macro desktop, by id only.
  externalSearch: ['whatsappPairing'],
});

export const bookingLinksRoute = defineRoute({
  id: 'view-booking-links',
  path: 'scheduling',
  search: [bookingLinksSearch.namespace],
});
// Native views use the view- prefix for the split-content round trip.
export const calendarSearchRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-calendar-search',
  path: 'calendar/search',
});
export const calendarSettingsRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-calendar-settings',
  path: 'calendar/settings',
});
export const calendarSplitRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: CALENDAR_ROUTE_ID,
  path: 'calendar/:period',
  params: calendarPeriodParams,
  serializeParams: ({ period }) => ({
    period: calendarPeriodPath(period),
  }),
  search: [CALENDAR_SEARCH_NAMESPACE],
  externalSearch: ['eventId'],
  claim: () => ({ namespace: 'component', id: CALENDAR_VIEW_ID }),
});

export const callsRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-calls',
  path: 'calls',
  search: '*' as const,
  claim: () => ({ namespace: 'component', id: 'calls' }),
});

export const callsCallRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'calls-call',
  path: 'call/:callId',
  params: z.object({ callId: z.string().min(1) }),
  search: [callDetailSearch.namespace],
  externalSearch: [CALL_URL_PARAMS.transcriptId, CALL_URL_PARAMS.messageId],
  remountKey: ({ callId }) => callId,
  claim: ({ callId }) => ({ namespace: 'block', id: `call:${callId}` }),
  toReference: ({ callId }) => uuidRouteReference(callId, 'call'),
});

export const callDetailRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'call-detail',
  path: 'call/:callId',
  params: z.object({ callId: z.string().min(1) }),
  search: [callDetailSearch.namespace],
  externalSearch: [CALL_URL_PARAMS.transcriptId, CALL_URL_PARAMS.messageId],
  remountKey: ({ callId }) => callId,
  claim: ({ callId }) => ({ namespace: 'block', id: `call:${callId}` }),
});

/** An agent teammate's computer screen: watch it, and take over (`agent-screen`). */
export const agentScreenRoute = defineRoute({
  id: AGENT_SCREEN_ROUTE_ID,
  path: 'screen/:harnessId',
  params: z.object({ harnessId: z.string().min(1) }),
  remountKey: ({ harnessId }) => harnessId,
  claim: ({ harnessId }) => ({
    namespace: 'component',
    id: `${AGENT_SCREEN_ROUTE_ID}:${harnessId}`,
  }),
});

export const companiesRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-companies',
  path: 'companies',
  search: '*' as const,
  externalSearch: ['crmView'],
  state: crmRecordTrailSchema,
  claim: () => ({ namespace: 'component', id: 'companies' }),
  toReference: (_, query) => crmViewReference(query),
});

/** A company or contact opened from a Customers list. */
export const crmRecordRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'companies-record',
  path: ':recordType/:recordId/:section?',
  params: crmRecordParams,
  state: crmRecordTrailSchema,
  claim: crmRecordClaim,
  toReference: crmRecordReference,
});

export const crmPipelineRecordRoute = defineRoute({
  id: 'companies-pipeline-record',
  path: ':recordType/:recordId/:section?',
  params: crmRecordParams,
  state: crmRecordTrailSchema,
  claim: crmRecordClaim,
  toReference: crmRecordReference,
});

/** An item opened from a Customers activity view or record section. */
export const crmItemRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'companies-item',
  path: ':itemType/:itemId/:itemFileType?/:itemSubType?',
  params: crmItemParams,
  state: crmItemStateSchema,
  claim: (params) => ({
    namespace: 'block',
    id: `${driveDocumentBlockType(crmItemBlockType(params))}:${params.itemId}`,
  }),
  toReference: (params) =>
    uuidRouteReference(params.itemId, crmItemBlockType(params)),
});

export const crmPipelineItemRoute = defineRoute({
  ...crmItemRoute,
  id: 'companies-pipeline-item',
});

/** A typed record section already identifies the selected item's renderer. */
export const crmRecordItemRoute = defineRoute({
  ...crmItemRoute,
  id: 'companies-record-item',
  path: ':recordType/:recordId/:section/:itemId',
  params: crmRecordItemParams,
});

export const crmPipelineRecordItemRoute = defineRoute({
  ...crmRecordItemRoute,
  id: 'companies-pipeline-record-item',
});

export const crmRecordFileItemRoute = defineRoute({
  ...crmItemRoute,
  id: 'companies-record-file-item',
  path: ':recordType/:recordId/:section?/:itemType/:itemId/:itemFileType?/:itemSubType?',
  params: crmRecordFileItemParams,
});

export const crmPipelineRecordFileItemRoute = defineRoute({
  ...crmRecordFileItemRoute,
  id: 'companies-pipeline-record-file-item',
});

/** A database opened from the retired Customers Databases view; redirects to it. */
export const crmRetiredDatabaseRoute = defineRoute({
  id: CRM_RETIRED_DATABASES_ROUTE_IDS.database,
  path: 'database/:databaseId',
  params: crmRetiredDatabaseParams,
  toReference: ({ databaseId }) => uuidRouteReference(databaseId, 'database'),
});

export const crmPipelineRetiredDatabaseRoute = defineRoute({
  ...crmRetiredDatabaseRoute,
  id: CRM_RETIRED_DATABASES_ROUTE_IDS.pipelineDatabase,
});

/** A record's retired Databases section, or a database opened from it; redirects. */
export const crmRetiredRecordDatabasesRoute = defineRoute({
  id: CRM_RETIRED_DATABASES_ROUTE_IDS.record,
  path: ':recordType/:recordId/databases/:databaseId?',
  params: crmRetiredRecordDatabasesParams,
  toReference: ({ recordType, recordId, databaseId }) =>
    databaseId
      ? uuidRouteReference(databaseId, 'database')
      : uuidRouteReference(recordId, recordType),
});

export const crmPipelineRetiredRecordDatabasesRoute = defineRoute({
  ...crmRetiredRecordDatabasesRoute,
  id: CRM_RETIRED_DATABASES_ROUTE_IDS.pipelineRecord,
});

export const crmPipelineRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'companies-pipeline',
  path: 'pipeline/:pipelineId',
  params: crmPipelineParams,
  state: crmRecordTrailSchema,
  claim: ({ pipelineId }) => ({
    namespace: 'block',
    id: `pipeline:${pipelineId}`,
  }),
  toReference: ({ pipelineId }) => crmPipelineReference(pipelineId),
});

export const foldersRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-folders',
  path: 'folders',
  search: '*' as const,
  claim: () => ({ namespace: 'component', id: 'folders' }),
});

export const searchRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'view-search',
  path: 'search',
  search: '*' as const,
  state: mobileSearchRouteStateSchema,
  claim: () => ({ namespace: 'component', id: 'search' }),
  // Each visit owns its query and result scroll state, even in a reused pane.
  remountKey: (_params, { entryId }) => entryId,
});

export const prDetailRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'pr-detail',
  path: 'pr/:foreignEntityId',
  params: z.object({ foreignEntityId: z.string().min(1) }),
  remountKey: ({ foreignEntityId }) => foreignEntityId,
  claim: ({ foreignEntityId }) => ({
    namespace: 'block',
    id: `pr:${foreignEntityId}`,
  }),
  search: [changesSearch.namespace],
});

const debugComponentIds = [
  'ui',
  'icon-gallery',
  'create-menu-demo',
  ...(LOCAL_ONLY
    ? [
        'theme-edit-3',
        'theme-debug',
        'core',
        'md',
        'data',
        'chat',
        'chat-tool',
        'static-markdown-stream',
        'resize',
        'notifications-playground',
        'props-debug',
        'entity-debug',
        'quick-access-list',
        'hotkey-debugger',
        'user-icon',
        'dynamic-ui',
        'agent-ui',
        'calendar-composer-debug',
        'agent-progress',
        'agent-changes-ui',
        'diff-view-ui',
      ]
    : []),
  ...(import.meta.env.DEV ? ['spreadsheet-demo'] : []),
  ...(DEV_MODE_ENV
    ? [
        'document-where-playground',
        'md-parse',
        'md-builder',
        'collab-surface-demo',
      ]
    : []),
];

/** Registered debug views, behind their environment gates. */
export const debugRoutes = debugComponentIds.map((componentId) => ({
  componentId,
  route: defineRoute({
    id: `view-${componentId}`,
    path: `debug/${componentId}`,
    aliases: [`component/${componentId}`],
    search: '*' as const,
    externalSearch: componentId === 'ui' ? ['ui'] : [],
    claim: () => ({ namespace: 'component', id: componentId }),
  }),
}));

/** Pre-router `type/id` URLs; the middleware upgrades the ones that have a route now. */
export const legacyContentRoute = defineRoute({
  id: 'legacy-content',
  info: {
    navigableByAgent: { params: { type: LEGACY_TYPES_OPEN_TO_AGENTS } },
  } satisfies SplitRouteInfo,
  path: ':type/:id',
  search: '*',
  params: z
    .object({ type: z.string().min(1), id: z.string().min(1) })
    .refine(({ type, id }) => decodeLegacyPair(type, id) !== undefined),
  externalSearch: (entry) => {
    const { type } = routeParams(entry.location.route);
    if (type === 'email') return Object.values(EMAIL_URL_PARAMS);
    if (type === 'channel') return Object.values(CHANNEL_URL_PARAMS);
    if (type === 'company' || type === 'contact') return [COMMENT_LINK_PARAM];
    // A touch page shows documents here, as full blocks that read the link's
    // comment or place from the URL.
    return documentLocationKeys(type);
  },
  claim: ({ type, id }) => {
    const content = decodeLegacyPair(type, id);
    if (!content) return;

    if (content.type === 'agent') return { namespace: 'agent', id };

    if (content.type === 'component') {
      const [section, conversationId] = agentsRouteSegments(content.id) ?? [];
      if (section === 'agent-dms' && conversationId) {
        return { namespace: 'block', id: `channel:${conversationId}` };
      }
      if (section && conversationId) {
        return {
          namespace: section === 'agent-chats' ? 'chat' : 'agent',
          id: conversationId,
        };
      }
      return { namespace: 'component', id: content.id };
    }

    return {
      namespace: 'block',
      id: `${content.aliasContext?.baseType ?? content.type}:${id}`,
    };
  },
  toReference: ({ type, id }, query) => {
    const project = type === 'component' ? parseProjectRoute(id) : undefined;
    return project
      ? projectReference(project.id, project.discussionId)
      : withDatabaseLinkParams(uuidRouteReference(id, type), query);
  },
});

/** Catches any pane path no other route matches; listed last. */
export const notFoundRoute = defineRoute({
  id: NOT_FOUND_ROUTE_ID,
  path: '*segments',
});
