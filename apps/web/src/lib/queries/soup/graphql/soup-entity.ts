import { readEntityAppearance } from '@app/features/entity-appearance/core/appearance';
import {
  blockNameToDefaultFile,
  itemToSafeName,
} from '@core/constant/allBlocks';
import type {
  AgentSessionEntity,
  CallEntity,
  ChannelEntity,
  ChannelThreadEntity,
  ChatEntity,
  CrmCompanyEntity,
  CrmContactEntity,
  DatabaseEntity,
  DocumentEntity,
  EmailEntity,
  FormEntity,
  GithubPullRequestEntity,
  HarnessEntity,
  InitiativeEntity,
  ProjectEntity,
  TeamEntity,
} from '@entity';
import { type GithubPullRequestLabel, toSubType } from '@entity/types/entity';
import { notificationStateFromGraphql } from '@notifications/notification-state';
import { mapGraphqlNotifications } from '@queries/notification/graphql/map-notification';
import {
  mapDocumentSubType,
  mapGraphqlAgentSessionRow,
  mapGraphqlProperties,
  normalizeChannelType,
} from '@queries/soup/graphql/record-fields';
import type { EnrichedGithubPullRequest } from '@service-auth/generated/schemas';
import { emailThreadSortTs } from '@service-storage/email-thread-sort';
import type {
  GithubPullRequest,
  SoupCalendarEventTime,
  SoupProperty,
  StoredGithubPullRequest,
} from '@service-storage/generated/schemas';
import type { GraphqlEmailView } from '@service-storage/graphql/generated/graphql';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { match, P } from 'ts-pattern';
import {
  calendarReminderTimestamp,
  finishSoupEntity,
  type GraphqlSoupEntity,
  isCalendarAttachment,
  normalizeSentinelTs,
} from './soup-entity-facts';

export type { GraphqlSoupEntity } from './soup-entity-facts';

type SoupRecord<T extends GraphqlSoupItem['__typename']> = Extract<
  GraphqlSoupItem,
  { __typename: T }
>;

type ChannelMessage = SoupRecord<'GraphqlSoupChannel'>['latestMessage'];

const channelMessage = (message: ChannelMessage) =>
  message
    ? {
        messageId: message.messageId,
        threadId: message.threadId ?? undefined,
        content: message.content,
        mentions: message.mentions ?? [],
        senderId: message.senderId,
        createdAt: message.createdAt,
      }
    : undefined;

/**
 * Whether `record` has a Soup row at all. Database rows are not Soup rows, and
 * the server no longer returns reminders. A group lists the ids of these.
 */
export function graphqlSoupRecordHasRow(record: GraphqlSoupItem): boolean {
  return !ROWLESS.has(record.__typename);
}

const ROWLESS: ReadonlySet<GraphqlSoupItem['__typename']> = new Set([
  'GraphqlSoupDatabaseRow',
  'GraphqlSoupReminder',
]);

type ViewerPermission = SoupRecord<'GraphqlSoupDatabase'>['viewerPermission'];

/** The viewer's access level on a record, when the server resolved one. */
function viewerAccessLevel(
  permission: ViewerPermission
): DatabaseEntity['grant'] | undefined {
  if (permission?.__typename !== 'GraphqlAccessLevelPermission')
    return undefined;
  return match(permission.accessLevel)
    .with('VIEW', () => 'view' as const)
    .with('COMMENT', () => 'comment' as const)
    .with('EDIT', () => 'edit' as const)
    .with('OWNER', () => 'owner' as const)
    .exhaustive(() => undefined);
}

/** A form's access as the forms service names it: comment access responds. */
function formAccess(
  level: DatabaseEntity['grant'] | undefined
): FormEntity['access'] {
  if (level === 'owner') return 'owner';
  if (level === 'edit') return 'edit';
  return 'view';
}

/**
 * Whether a view may render `record`: a Soup row that is not an initiative's
 * description document. A foreign entity is displayable even where a list
 * leaves it out (`graphqlSoupRecordListed`).
 */
export function graphqlSoupRecordDisplayable(record: GraphqlSoupItem): boolean {
  return (
    graphqlSoupRecordHasRow(record) &&
    (record.__typename !== 'GraphqlSoupDocument' ||
      record.subType?.__typename !== 'GraphqlInitiativeDescriptionSubType')
  );
}

/** The properties a row groups by, for the record types that carry them. */
export function graphqlSoupRecordProperties(
  record: GraphqlSoupItem
): SoupProperty[] | undefined {
  return match(record)
    .with(
      {
        __typename: P.union(
          'GraphqlSoupDatabaseRow',
          'GraphqlSoupReminder',
          'GraphqlSoupDatabase',
          'GraphqlSoupForm',
          // The REST row for an event has no properties.
          'GraphqlSoupCalendarEvent',
          'GraphqlSoupChannel',
          'GraphqlSoupCall',
          'GraphqlSoupCrmCompany',
          'GraphqlSoupForeignEntity'
        ),
      },
      () => undefined
    )
    .with(
      {
        __typename: P.union(
          'GraphqlSoupInitiative',
          'GraphqlSoupDocument',
          'GraphqlSoupAgentSession',
          'GraphqlSoupChat',
          'GraphqlSoupProject',
          'GraphqlSoupEmailThread',
          'GraphqlSoupChannelMessage',
          'GraphqlSoupCrmContact',
          'GraphqlSoupHarness',
          'GraphqlSoupTeam'
        ),
      },
      (record) =>
        'properties' in record
          ? mapGraphqlProperties(
              record.properties,
              record.__typename === 'GraphqlSoupDocument'
                ? record.taskDependencies?.properties
                : undefined
            )
          : undefined
    )
    .exhaustive(() => undefined);
}

/**
 * Whether a list shows `record`. Database rows and reminders are never Soup
 * entities, nor is an initiative's description document; a foreign entity is
 * listed only when the view shows the sources this app renders.
 */
export function graphqlSoupRecordListed(
  record: GraphqlSoupItem,
  options: { showSupportedForeignEntities?: boolean }
): boolean {
  return match(record)
    .with(
      {
        __typename: P.union('GraphqlSoupDatabaseRow', 'GraphqlSoupReminder'),
      },
      () => false
    )
    .with(
      { __typename: 'GraphqlSoupDocument' },
      (record) =>
        record.subType?.__typename !== 'GraphqlInitiativeDescriptionSubType'
    )
    .with(
      { __typename: 'GraphqlSoupForeignEntity' },
      (record) =>
        options.showSupportedForeignEntities === true &&
        record.foreignEntitySource === 'github_pull_request'
    )
    .with(
      {
        __typename: P.union(
          'GraphqlSoupInitiative',
          'GraphqlSoupAgentSession',
          'GraphqlSoupChat',
          'GraphqlSoupProject',
          'GraphqlSoupEmailThread',
          'GraphqlSoupChannel',
          'GraphqlSoupChannelMessage',
          'GraphqlSoupCall',
          'GraphqlSoupCrmContact',
          'GraphqlSoupCrmCompany',
          'GraphqlSoupHarness',
          'GraphqlSoupTeam',
          'GraphqlSoupCalendarEvent',
          // Opt-in kinds: only a list that asks for them gets them.
          'GraphqlSoupDatabase',
          'GraphqlSoupForm'
        ),
      },
      () => true
    )
    .exhaustive(() => false);
}

/**
 * The entity a Soup view renders for a GraphQL record, built from the record
 * in one step. It equals what mapping the record to the REST Soup item and
 * that item to its entity gave (`soup-entity.test.ts` checks every schema type
 * against goldens recorded from that composition), and is undefined for a
 * record no list renders.
 */
export function graphqlSoupEntity(
  record: GraphqlSoupItem,
  options?: {
    emailView?: GraphqlEmailView | null;
    /**
     * Also map an initiative's description document, which no list shows;
     * page coverage still counts its timestamp.
     */
    includeHidden?: boolean;
    /**
     * Server stamps a feed carries beside the record (the REST item's
     * `touched_at` and `notified_at`), resolved through the same floors.
     */
    stamps?: { touchedAt?: string | null; notifiedAt?: string | null };
  }
): GraphqlSoupEntity | undefined {
  const frecencyScore = record.frecencyScore ?? 0;
  const notifications = mapGraphqlNotifications(record.notifications);
  const stamps = options?.stamps;
  const finish = (
    entity: GraphqlSoupEntity,
    reminderNotifiedAt: string | null | undefined = null
  ) =>
    finishSoupEntity(entity, {
      serverTouchedAt: stamps?.touchedAt,
      serverNotifiedAt: stamps?.notifiedAt ?? reminderNotifiedAt,
      isFavorited: record.isFavorited,
      notifications,
    });

  return match(record)
    .with(
      { __typename: 'GraphqlSoupDatabaseRow' },
      { __typename: 'GraphqlSoupReminder' },
      () => undefined
    )

    .with({ __typename: 'GraphqlSoupDatabase' }, (record) =>
      finish({
        id: record.id,
        type: 'database',
        name: record.databaseName,
        appearance: readEntityAppearance(record.appearance),
        ownerId: record.ownerId,
        createdAt: record.createdAt,
        updatedAt: record.updatedAt,
        deletedAt: record.deletedAt ?? undefined,
        projectId: record.projectId ?? undefined,
        notifications,
        frecencyScore,
        grant: viewerAccessLevel(record.viewerPermission) ?? 'view',
      } as DatabaseEntity)
    )

    .with({ __typename: 'GraphqlSoupForm' }, (record) =>
      finish({
        id: record.id,
        type: 'form',
        name: record.formName,
        appearance: readEntityAppearance(record.appearance),
        ownerId: record.ownerId,
        createdAt: record.createdAt,
        updatedAt: record.updatedAt,
        deletedAt: record.deletedAt ?? undefined,
        projectId: record.projectId ?? undefined,
        notifications,
        frecencyScore,
        access: formAccess(viewerAccessLevel(record.viewerPermission)),
      } as FormEntity)
    )

    .with({ __typename: 'GraphqlSoupInitiative' }, (record) => {
      const name = record.displayName ?? 'Untitled project';
      return finish({
        id: record.id,
        appearance: readEntityAppearance(record.appearance),
        ...(record.folderId ? { folderId: record.folderId } : {}),
        ...(record.parentFolderId
          ? { parentFolderId: record.parentFolderId }
          : {}),
        ownerId: record.metadata.ownerId ?? '',
        createdAt: record.metadata.createdAt ?? '',
        updatedAt: record.metadata.updatedAt ?? '',
        viewedAt: record.metadata.viewedAt,
        properties: mapGraphqlProperties(record.properties),
        notifications,
        type: 'initiative',
        name: name || 'Untitled project',
        frecencyScore,
      } as InitiativeEntity);
    })

    .with({ __typename: 'GraphqlSoupDocument' }, (record) => {
      const rawSubType = mapDocumentSubType(
        record.subType,
        record.taskDependencies
      );
      if (
        rawSubType?.type === 'initiative_description' &&
        !options?.includeHidden
      )
        return undefined;
      const fileType = record.fileType ?? undefined;
      const subType = toSubType(rawSubType);
      return finish({
        id: record.id,
        appearance: readEntityAppearance(record.appearance),
        ownerId: record.ownerId,
        createdAt: record.createdAt,
        updatedAt: record.updatedAt,
        viewedAt: record.viewedAt ?? undefined,
        deletedAt: record.deletedAt ?? undefined,
        documentVersionId: 0,
        ...('viewerPermission' in record
          ? { viewerPermission: record.viewerPermission }
          : {}),
        properties: mapGraphqlProperties(
          record.properties,
          record.taskDependencies?.properties
        ),
        ...(record.taskDependencies
          ? {
              isBlocked: record.taskDependencies.isBlocked,
              openBlockerIds: record.taskDependencies.openBlockerIds,
            }
          : {}),
        notifications,
        type: 'document',
        frecencyScore,
        fileType,
        projectId: record.projectId ?? undefined,
        subType: subType ?? undefined,
        name: itemToSafeName({
          type: 'document',
          name: record.documentName,
          fileType,
          subType,
        }),
      } as DocumentEntity);
    })

    .with({ __typename: 'GraphqlSoupAgentSession' }, (record) => {
      const row = mapGraphqlAgentSessionRow(record);
      return finish({
        ...row,
        notifications,
        type: 'agent_session',
        name: row.name || 'Agent session',
        frecencyScore,
      } as AgentSessionEntity);
    })

    .with({ __typename: 'GraphqlSoupChat' }, (record) => {
      return finish({
        id: record.id,
        model: record.model,
        ownerId: record.ownerId,
        isPersistent: record.isPersistent,
        createdAt: record.createdAt,
        updatedAt: record.updatedAt,
        viewedAt: record.viewedAt ?? undefined,
        deletedAt: record.deletedAt ?? undefined,
        properties: mapGraphqlProperties(record.properties),
        notifications,
        type: 'chat',
        name: record.chatName || 'New Chat',
        frecencyScore,
        projectId: record.projectId ?? undefined,
      } as ChatEntity);
    })
    .with({ __typename: 'GraphqlSoupProject' }, (record) => {
      const appearance =
        record.appearance !== undefined && record.appearance !== null
          ? readEntityAppearance(record.appearance)
          : undefined;
      return finish({
        createdAt: record.createdAt,
        updatedAt: record.updatedAt,
        id: record.id,
        ownerId: record.ownerId,
        frecencyScore,
        viewedAt: record.viewedAt ?? undefined,
        projectId: record.parentId ?? undefined,
        ...(record.initiativeId ? { initiativeId: record.initiativeId } : {}),
        ...(appearance !== undefined ? { appearance } : {}),
        type: 'project',
        name: record.projectName || 'New Project',
        properties: mapGraphqlProperties(record.properties),
      } as ProjectEntity);
    })
    .with({ __typename: 'GraphqlSoupEmailThread' }, (record) => {
      return finish(emailEntity(record, frecencyScore, notifications, options));
    })
    .with({ __typename: 'GraphqlSoupChannel' }, (record) => {
      return finish({
        type: 'channel',
        unreadNotifications:
          'unreadNotifications' in record
            ? record.unreadNotifications.map((notification) => ({
                id: notification.id,
                state: notificationStateFromGraphql(notification.state),
                createdAt: notification.createdAt,
              }))
            : undefined,
        unreadMentions:
          'unreadMentions' in record
            ? record.unreadMentions.map((notification) => ({
                id: notification.id,
                state: notificationStateFromGraphql(notification.state),
              }))
            : undefined,
        id: record.id,
        name: record.channelName || 'Unknown Channel',
        channelType: normalizeChannelType(record.channelType),
        teamId: record.channelTeamId ?? undefined,
        ownerId: record.ownerId,
        updatedAt: record.updatedAt,
        createdAt: record.createdAt,
        participantIds: record.participants.map(
          (participant) => participant.userId
        ),
        isParticipant: record.isParticipant ?? true,
        viewedAt: record.viewedAt ?? record.interactedAt ?? undefined,
        interactedAt: record.interactedAt ?? undefined,
        latestMessage: channelMessage(record.latestMessage),
        latestRootMessage: channelMessage(record.latestNonThreadMessage),
        frecencyScore: record.frecencyScore ?? 0,
      } as ChannelEntity);
    })
    .with({ __typename: 'GraphqlSoupChannelMessage' }, (record) => {
      const latestReplyAt = record.effectiveUpdatedAt ?? undefined;
      const replyCount = record.replyCount ?? 0;
      const sortTs = latestReplyAt ?? record.updatedAt;
      return finish({
        type: 'channel_thread',
        id: record.id,
        name: 'Channel thread',
        channelId: record.channelId,
        messageId: record.id,
        threadId: record.id,
        senderId: record.senderId,
        sender: { id: record.senderId, type: 'user' },
        content: record.content ?? '',
        attachments: [],
        reactions: [],
        ownerId: record.senderId,
        createdAt: record.createdAt,
        updatedAt: sortTs,
        sortTs,
        editedAt: undefined,
        deletedAt: undefined,
        thread: { replyCount, latestReplyAt, preview: [] },
        replyCount,
        latestReplyAt,
      } as ChannelThreadEntity);
    })

    .with({ __typename: 'GraphqlSoupCall' }, (record) => {
      const channelName = record.channelName ?? undefined;
      const endedOrStarted = record.endedAt ?? record.startedAt;
      return finish({
        type: 'call',
        id: record.id,
        name:
          record.customName ?? channelName ?? blockNameToDefaultFile('call'),
        channelId: record.callChannelId ?? null,
        channelName,
        ownerId: record.createdBy,
        createdAt: record.startedAt,
        updatedAt: endedOrStarted,
        sortTs: endedOrStarted,
        isActive: record.isActive,
        status: record.status,
        attended: record.status === 'ATTENDED',
        durationMs: record.durationMs ?? undefined,
        participantIds: record.participants.map(
          (participant) => participant.userId
        ),
        guests: record.guests.map((guest) => ({
          id: guest.id,
          displayName: guest.displayName,
          joinedAt: guest.joinedAt,
          leftAt: guest.leftAt ?? undefined,
        })),
        summary: record.summary ?? undefined,
        properties: mapGraphqlProperties(record.properties),
      } as CallEntity);
    })

    .with({ __typename: 'GraphqlSoupCrmContact' }, (record) => {
      return finish({
        id: record.id,
        teamId: record.contactTeamId,
        companyId: record.contactCompanyId,
        companyName: record.contactCompanyName,
        email: record.contactEmail,
        role: record.contactRole,
        hidden: record.hidden,
        firstInteraction: record.firstInteraction,
        lastInteraction: record.lastInteraction,
        createdAt: record.createdAt,
        updatedAt: record.updatedAt,
        viewedAt: record.viewedAt,
        properties: mapGraphqlProperties(record.properties),
        notifications,
        type: 'crm_contact',
        name: record.crmContactName?.trim() || record.contactEmail || '',
        ownerId: record.contactTeamId,
        sortTs: record.lastInteraction,
        frecencyScore,
      } as CrmContactEntity);
    })
    .with({ __typename: 'GraphqlSoupCrmCompany' }, (record) => {
      return finish({
        type: 'crm_company',
        id: record.id,
        teamId: record.crmTeamId,
        name: record.crmCompanyName || record.domains[0] || 'Unknown Company',
        ownerId: record.crmTeamId,
        description: record.description ?? undefined,
        iconUrl: record.iconUrl,
        customLogoFileId: record.customLogoFileId,
        emailSync: record.emailSync,
        hidden: record.hidden,
        createdAt: record.createdAt,
        updatedAt: record.updatedAt,
        viewedAt: record.viewedAt ?? undefined,
        sortTs: record.updatedAt,
        frecencyScore,
        domains: record.domains.map((domain) => ({
          id: `${record.id}:${domain}`,
          companyId: record.id,
          domain,
          createdAt: record.createdAt,
        })),
        properties: mapGraphqlProperties(record.properties),
      } satisfies CrmCompanyEntity);
    })
    .with({ __typename: 'GraphqlSoupHarness' }, (record) => {
      return finish({
        id: record.id,
        name: record.harnessName,
        ownerId: record.ownerId,
        createdAt: record.createdAt,
        updatedAt: record.updatedAt,
        type: 'harness',
      } as HarnessEntity);
    })
    .with({ __typename: 'GraphqlSoupTeam' }, (record) => {
      return finish({
        id: record.id,
        name: record.teamName,
        ownerId: record.ownerId,
        type: 'team',
      } as TeamEntity);
    })
    .with({ __typename: 'GraphqlSoupForeignEntity' }, (record) => {
      return finish(foreignEntity(record));
    })
    .with({ __typename: 'GraphqlSoupCalendarEvent' }, (record) => {
      // The GraphQL schema types `time` as a JSON scalar of exactly the REST
      // wire shape.
      const time = record.time as SoupCalendarEventTime;
      return finish(
        {
          type: 'calendar_event',
          id: record.id,
          name: record.calendarEventTitle,
          ownerId: record.ownerId,
          status: record.calendarEventStatus,
          time:
            time.kind === 'timed'
              ? { kind: 'timed', startsAt: time.startsAt, endsAt: time.endsAt }
              : {
                  kind: 'allDay',
                  startDate: time.startDate,
                  endDate: time.endDate,
                },
          conferenceUrl: record.conferenceUrl ?? undefined,
          isReadOnly: record.isReadOnly,
          createdAt: record.createdAt,
          updatedAt: record.updatedAt,
          properties: mapGraphqlProperties(record.properties),
          frecencyScore,
        } as GraphqlSoupEntity,
        // Calendar sync can update old events long after their reminders
        // fired: date the row by the attached reminder's delivery instead.
        calendarReminderTimestamp(notifications)
      );
    })
    .exhaustive(() => undefined);
}

function emailEntity(
  record: SoupRecord<'GraphqlSoupEmailThread'>,
  frecencyScore: number,
  notifications: ReturnType<typeof mapGraphqlNotifications>,
  options: { emailView?: GraphqlEmailView | null } | undefined
): EmailEntity {
  const attachments = record.attachments.map((attachment) => ({
    id: attachment.id,
    filename: attachment.filename ?? undefined,
    mimeType: attachment.mimeType ?? undefined,
    sizeBytes: attachment.sizeBytes ?? undefined,
    contentId: attachment.contentId ?? undefined,
  }));
  // Native invitations can arrive as calendar parts without attachments.
  const hasCalendarInvite =
    'mailDraftState' in record &&
    (record.mailDraftState?.baseline.hasCalendarAttachment === true ||
      record.mailDraftState?.drafts.some(
        (draft) => draft.facts.hasCalendarAttachment
      ) === true);
  const labels = record.labels.map((label) => ({
    id: label.id,
    linkId: label.linkId,
    providerLabelId: label.providerLabelId,
    name: label.name,
    createdAt: label.createdAt,
    messageListVisibility: label.messageListVisibility,
    labelListVisibility: label.labelListVisibility,
    type: label.type,
  }));
  // Spam and Trash rows show the message and date their own page picked:
  // opening the thread or reading another view rewrites the shared fields.
  const page = 'pagePreview' in record ? record.pagePreview : undefined;
  const preview = page
    ? { ...page, emailName: page.subject }
    : {
        emailName: record.emailName,
        snippet: record.snippet,
        isDraft: record.isDraft,
        senderEmail: record.senderEmail,
        senderName: record.senderName,
        senderPhotoUrl: record.senderPhotoUrl,
        sortTs: emailThreadSortTs(record, options?.emailView),
      };
  return {
    id: record.id,
    providerId: record.providerId ?? undefined,
    ownerId: record.ownerId,
    inboxVisible: record.inboxVisible,
    hasReceivedMail: record.hasReceivedMail,
    senderPhotoUrl: preview.senderPhotoUrl ?? undefined,
    isRead: record.isRead,
    isDraft: preview.isDraft,
    isImportant: record.isImportant,
    isSignal: record.isSignal,
    labels,
    properties: mapGraphqlProperties(record.properties),
    notifications,
    createdAt: record.createdAt,
    updatedAt: record.updatedAt,
    sortTs: normalizeSentinelTs(preview.sortTs),
    senderEmail: preview.senderEmail ?? undefined,
    senderName: preview.senderName ?? undefined,
    snippet: preview.snippet ?? undefined,
    done: !record.inboxVisible,
    type: 'email',
    name: preview.emailName || 'Email Thread',
    frecencyScore,
    viewedAt: record.viewedAt ?? undefined,
    projectId: record.projectId ?? undefined,
    // The thread preview has no link id of its own; its participants and
    // labels are scoped to the owning inbox, so they share its link id.
    linkId: record.participants[0]?.linkId ?? labels[0]?.linkId,
    participants: record.participants.map((participant) => ({
      email: participant.email ?? '',
      name: participant.name ?? '',
    })),
    hasIcsAttachment:
      hasCalendarInvite || attachments.some(isCalendarAttachment),
    // Inline images (signature logos, pasted screenshots) carry a Content-ID.
    hasFileAttachment: attachments.some(
      (attachment) =>
        !isCalendarAttachment(attachment) &&
        !(attachment.contentId && attachment.mimeType?.startsWith('image/'))
    ),
    attachments: attachments.map((attachment) => ({
      id: attachment.id,
      filename: attachment.filename,
      mimeType: attachment.mimeType,
      sizeBytes: attachment.sizeBytes,
    })),
  } as EmailEntity;
}

function foreignEntity(
  record: SoupRecord<'GraphqlSoupForeignEntity'>
): GithubPullRequestEntity {
  // Soup carries stored PR fields, but older records can lack later additions.
  const metadata = record.sourceMetadata as unknown as GithubPullRequest &
    EnrichedGithubPullRequest &
    Partial<
      Pick<
        StoredGithubPullRequest,
        | 'head'
        | 'base'
        | 'defaultBranch'
        | 'githubCreatedAt'
        | 'githubUpdatedAt'
        | 'authorGithubUserId'
        | 'assignees'
        | 'requestedReviewers'
        | 'requestedReviewerGithubUserIds'
        | 'reviews'
        | 'reviewDecision'
        | 'stack'
      >
    > & { labels?: GithubPullRequestLabel[] | null };
  const status: GithubPullRequestEntity['metadata']['status'] = match(
    metadata.status
  )
    .with('merged', 'closed', (status) => status)
    .otherwise(() => 'open');
  return {
    type: 'foreign',
    id: record.id,
    name: metadata.name ?? metadata.displayName,
    ownerId: record.storedForId,
    createdAt: record.createdAt,
    updatedAt: record.updatedAt,
    foreignSource: 'github_pull_request',
    foreignId: record.foreignEntityId,
    storedForId: record.storedForId,
    storedForAuthEntity: record.storedForAuthEntity,
    metadata: {
      number: metadata.number,
      name: metadata.name ?? metadata.displayName,
      owner: metadata.owner,
      repo: metadata.repo,
      url: metadata.url,
      status,
      additions: metadata.additions ?? 0,
      deletions: metadata.deletions ?? 0,
      comments: metadata.comments ?? [],
      checks: metadata.checks?.filter(Boolean) ?? [],
      labels: metadata.labels ?? [],
      authorLogin: metadata.authorLogin ?? undefined,
      authorId: metadata.authorId ?? undefined,
      description: metadata.description ?? undefined,
      headBranch: metadata.head?.name ?? undefined,
      baseBranch: metadata.base?.name ?? undefined,
      defaultBranch: metadata.defaultBranch ?? undefined,
      githubCreatedAt: metadata.githubCreatedAt ?? undefined,
      githubUpdatedAt: metadata.githubUpdatedAt ?? undefined,
      authorGithubUserId:
        metadata.authorGithubUserId ?? metadata.authorId?.toString(),
      assignees: metadata.assignees ?? undefined,
      requestedReviewers: metadata.requestedReviewers ?? undefined,
      draft: metadata.draft ?? undefined,
      requestedReviewerGithubUserIds:
        metadata.requestedReviewerGithubUserIds ?? undefined,
      reviews: metadata.reviews ?? undefined,
      reviewDecision: metadata.reviewDecision ?? undefined,
      stack: metadata.stack,
      mergedBy: metadata.mergedBy ?? undefined,
      closedBy: metadata.closedBy ?? undefined,
      mergedAt: metadata.mergedAt ?? undefined,
      closedAt: metadata.closedAt ?? undefined,
    },
  };
}
