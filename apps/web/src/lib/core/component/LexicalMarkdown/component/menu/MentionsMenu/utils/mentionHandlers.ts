import { toast } from '@core/component/Toast/Toast';
import type { EntityItem } from '@core/context/quickAccess';
import { recordMention } from '@core/signal/mention';
import type { DateOption } from '@core/util/dateSearch/useDateSearch';
import type { ChannelEntity, CrmCompanyEntity, EmailEntity } from '@entity';
import { $createDocumentMentionNode } from '@macro-inc/lexical-core';
import { Telemetry } from '@macro-inc/observability';
import { nanoid } from 'nanoid';
import { match } from 'ts-pattern';
import { REMOVE_INLINE_SEARCH_COMMAND } from '../../../../plugins';
import {
  INSERT_AWAIT_NODE_COMMAND,
  REPLACE_AWAIT_NODE_COMMAND,
} from '../../../../plugins/await';
import {
  INSERT_AGENT_SESSION_MENTION_COMMAND,
  INSERT_BOOKING_LINK_MENTION_COMMAND,
  INSERT_DATE_MENTION_COMMAND,
  INSERT_DOCUMENT_MENTION_COMMAND,
  INSERT_GROUP_MENTION_COMMAND,
} from '../../../../plugins/mentions';
import type {
  BookingLinkMentionItem,
  CalendarEventMentionItem,
  DatabaseRowMentionItem,
  HandlerDependencies,
  MentionItem,
} from '../../../../utils/mentionsUtils';
import { handleUserMention } from '../../../../utils/mentionsUtils';
import { getBlockNameFromEntity } from './entityUtils';

// Resolve the display name for a mention insert. `entity.name` is the
// happy path; falls back per-bucket so the inserted mention is never
// blank — empty string here would render an invisible mention until the
// preview fetch lands and re-triggers a Lexical render (typically only
// after the next keystroke).
function entityDisplayName(item: EntityItem): string {
  const name = item.data.name;
  if (name) return name;
  if (item.bucket === 'email') return 'No Subject';
  if (item.bucket === 'crm_company') {
    const domain = (item.data as CrmCompanyEntity).domains?.[0]?.domain;
    return domain ?? 'Unknown company';
  }
  return '';
}

/** Whether a mention inserted into this editor is recorded as a document reference. */
function tracksMentions(dependencies: HandlerDependencies): boolean {
  const { blockId, blockName, disableMentionTracking } = dependencies;
  return Boolean(
    blockId &&
      blockName !== 'channel' &&
      blockName !== 'chat' &&
      !disableMentionTracking
  );
}

/**
 * Insert an agent session chip. It is a reference, not a bot invocation, so
 * it skips the document/user attachment callbacks — but it is tracked like
 * any other entity mention so the session's References panel lists the doc.
 */
async function handleAgentSessionMention(
  session: { id: string; name?: string },
  dependencies: HandlerDependencies
): Promise<void> {
  const { editor, blockId } = dependencies;
  const mentionUuid =
    blockId && tracksMentions(dependencies)
      ? recordMention(blockId, 'agent_session', session.id)
      : undefined;
  editor.dispatchCommand(INSERT_AGENT_SESSION_MENTION_COMMAND, {
    id: session.id,
    label: session.name,
    ...(mentionUuid ? { mentionUuid } : {}),
  });
}

/**
 * Insert a CRM company or contact chip and record it as a reference of the
 * CRM record, so the record's References list includes this document. A CRM
 * reference does not share a file, invite a user, or notify the contact.
 */
async function handleCrmMention(
  item: EntityItem,
  dependencies: HandlerDependencies
): Promise<void> {
  const { editor, blockId } = dependencies;
  const entity = item.data;
  if (entity.type !== 'crm_contact' && entity.type !== 'crm_company') return;
  const mentionUuid =
    blockId && tracksMentions(dependencies)
      ? recordMention(blockId, entity.type, entity.id)
      : undefined;
  editor.dispatchCommand(INSERT_DOCUMENT_MENTION_COMMAND, {
    documentId: entity.id,
    documentName:
      entity.type === 'crm_contact'
        ? entity.name || entity.email || ''
        : entityDisplayName(item),
    blockName: entity.type === 'crm_contact' ? 'contact' : 'company',
    ...(mentionUuid ? { mentionUuid } : {}),
  });
}

/**
 * Handle entity mention (documents, channels, emails, etc.).
 */
async function handleEntityMention(
  item: EntityItem,
  dependencies: HandlerDependencies
): Promise<void> {
  const { editor, blockId, onDocumentMention, onEmailMention } = dependencies;

  const entity = item.data;
  if (entity.type === 'agent_session') {
    return await handleAgentSessionMention(entity, dependencies);
  }

  if (entity.type === 'crm_contact' || entity.type === 'crm_company') {
    return await handleCrmMention(item, dependencies);
  }

  const blockNameForMention = getBlockNameFromEntity(item);
  const itemName = entityDisplayName(item);

  let mentionId: string | undefined;
  if (blockId && tracksMentions(dependencies)) {
    const trackType = match(item.bucket)
      .with('channel', 'dm', () => 'channel' as const)
      .with('initiative', () => 'initiative' as const)
      .with('database', () => 'database' as const)
      .with('form', () => 'form' as const)
      .otherwise(() => 'document' as const);
    mentionId = recordMention(blockId, trackType, entity.id);
  }

  if (item.bucket === 'email') {
    onEmailMention?.(entity as unknown as EmailEntity);
  } else if (item.bucket !== 'initiative') {
    // Callers share or attach mentioned files; a project is neither.
    onDocumentMention?.(entity as unknown as any);
  }

  editor.dispatchCommand(INSERT_DOCUMENT_MENTION_COMMAND, {
    documentId: entity.id,
    documentName: itemName,
    blockName: blockNameForMention,
    mentionUuid: mentionId,
    channelType:
      item.bucket === 'channel' || item.bucket === 'dm'
        ? (entity as ChannelEntity).channelType
        : undefined,
  });
}

/**
 * Handle date mention from DateOption.
 */
async function handleDateMentionFromOption(
  dateOption: DateOption,
  dependencies: HandlerDependencies
): Promise<void> {
  const { editor } = dependencies;
  editor.dispatchCommand(INSERT_DATE_MENTION_COMMAND, {
    date: dateOption.date.toISOString(),
    displayFormat: dateOption.displayText,
  });
}

/**
 * Handle group mention (e.g., @here).
 */
async function handleGroupMentionItem(
  group: { id: string; groupAlias: string },
  dependencies: HandlerDependencies
): Promise<void> {
  const { editor } = dependencies;
  editor.dispatchCommand(INSERT_GROUP_MENTION_COMMAND, {
    groupAlias: group.groupAlias,
  });
}

function buildBookingUrl(profileId: string, slug: string): string {
  const hostname = window.location.hostname;
  const cleanHost =
    hostname === 'localhost' ? 'dev.macro.com' : hostname.replace('www.', '');
  return `https://${cleanHost}/app/book/${encodeURIComponent(profileId)}/${encodeURIComponent(slug)}`;
}

/**
 * Handle booking link mention insertion.
 */
async function handleBookingLinkMention(
  item: BookingLinkMentionItem,
  dependencies: HandlerDependencies
): Promise<void> {
  const { editor } = dependencies;
  const { profileId, slug, title } = item.data;
  editor.dispatchCommand(INSERT_BOOKING_LINK_MENTION_COMMAND, {
    profileId,
    slug,
    label: title,
    url: buildBookingUrl(profileId, slug),
  });
}

/**
 * Insert a calendar event chip, the same node Copy event pastes: a series
 * mention for a single event, an instance mention for a repeating one.
 * Posting it in a channel shares the event with the channel's members.
 */
async function handleCalendarEventMention(
  item: CalendarEventMentionItem,
  dependencies: HandlerDependencies
): Promise<void> {
  const { eventId, title, occurrenceKey } = item.data;
  dependencies.editor.dispatchCommand(INSERT_DOCUMENT_MENTION_COMMAND, {
    documentId: eventId,
    documentName: title,
    blockName: 'calendar',
    blockParams: occurrenceKey ? { occurrenceKey } : undefined,
  });
}

/**
 * Insert a WhatsApp group chip. Posting it in a channel shares the group with
 * the channel's members; nothing else tracks or attaches it.
 */
async function handleExternalChatMention(
  group: { id: string; name: string },
  dependencies: HandlerDependencies
): Promise<void> {
  dependencies.editor.dispatchCommand(INSERT_DOCUMENT_MENTION_COMMAND, {
    documentId: group.id,
    documentName: group.name,
    blockName: 'external_chat',
  });
}

/**
 * Mentioning your routine shares it as a template: everyone who can read the
 * message can activate their own copy from its card. The chip goes in only
 * once the template reflects the routine's current setup.
 */
async function handleRoutineMention(
  routine: { id: string; name: string },
  dependencies: HandlerDependencies
): Promise<void> {
  const { editor } = dependencies;
  // A routine is shared before its chip can open for others: show a pending
  // chip now and swap it for the real one once sharing finishes.
  const awaitId = nanoid(21);
  const pending = editor.dispatchCommand(INSERT_AWAIT_NODE_COMMAND, {
    awaitId,
    text: `Sharing ${routine.name}`,
  });
  const shared = await Telemetry.span(
    'routine.template.share',
    async (span) => {
      span.setAttr('routine.id', routine.id);
      span.setAttr('routine.template.source', 'mention');
      try {
        const { publishRoutineTemplate } = await import(
          '@app/features/routines/queries/templates'
        );
        await span.run(() => publishRoutineTemplate(routine.id));
        return true;
      } catch {
        span.error('Sharing the routine failed');
        return false;
      }
    }
  );
  if (!shared) {
    if (pending)
      editor.dispatchCommand(REPLACE_AWAIT_NODE_COMMAND, { awaitId });
    toast.failure('Could not share this routine', {
      subtext: 'Please try again',
    });
    return;
  }
  if (!pending) {
    editor.dispatchCommand(INSERT_DOCUMENT_MENTION_COMMAND, {
      documentId: routine.id,
      documentName: routine.name,
      blockName: 'routine',
    });
    return;
  }
  editor.dispatchCommand(REPLACE_AWAIT_NODE_COMMAND, {
    awaitId,
    $createReplacement: () =>
      $createDocumentMentionNode({
        documentId: routine.id,
        documentName: routine.name,
        blockName: 'routine',
        createdAt: Date.now(),
      }),
  });
}

/**
 * Insert a pipeline chip. It links to the pipeline and shares nothing, and
 * isn't a reference of the pipeline: a reader without access sees a chip
 * they can't open.
 */
async function handlePipelineMention(
  pipeline: { id: string; name: string },
  dependencies: HandlerDependencies
): Promise<void> {
  dependencies.editor.dispatchCommand(INSERT_DOCUMENT_MENTION_COMMAND, {
    documentId: pipeline.id,
    documentName: pipeline.name,
    blockName: 'pipeline',
  });
}

/**
 * Insert a clickable database-row chip referencing the row within its parent
 * database and table. Access stays inherited from the parent database.
 */
async function handleDatabaseRowMention(
  item: DatabaseRowMentionItem,
  dependencies: HandlerDependencies
): Promise<void> {
  const { id, databaseId, tableId, title } = item.data;
  dependencies.editor.dispatchCommand(INSERT_DOCUMENT_MENTION_COMMAND, {
    documentId: id,
    documentName: title || 'Untitled row',
    blockName: 'database_row',
    blockParams: { databaseId, tableId },
  });
}

/**
 * Creates a handler for MentionItem selection.
 */
export function createItemHandler(dependencies: HandlerDependencies) {
  return async (item: MentionItem): Promise<void> => {
    if (!item) return;
    dependencies.editor.dispatchCommand(
      REMOVE_INLINE_SEARCH_COMMAND,
      undefined
    );
    switch (item.kind) {
      case 'user':
        return await handleUserMention(item.data, dependencies);
      case 'date':
        return await handleDateMentionFromOption(item.data, dependencies);
      case 'group':
        return await handleGroupMentionItem(item.data, dependencies);
      case 'agentSession':
        return await handleAgentSessionMention(
          { id: item.id, name: item.data.name },
          dependencies
        );
      case 'bookingLink':
        return await handleBookingLinkMention(item, dependencies);
      case 'calendarEvent':
        return await handleCalendarEventMention(item, dependencies);
      case 'entity':
        return await handleEntityMention(item, dependencies);
      case 'externalChat':
        return await handleExternalChatMention(item.data, dependencies);
      case 'routine':
        return await handleRoutineMention(item.data, dependencies);
      case 'pipeline':
        return await handlePipelineMention(item.data, dependencies);
      case 'databaseRow':
        return await handleDatabaseRowMention(item, dependencies);
    }
  };
}
