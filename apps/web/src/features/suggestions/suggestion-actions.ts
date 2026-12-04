import { openAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { getChannelParams } from '@app/features/block-channel/utils/link';
import { openCalendarView } from '@app/features/calendar-view/calendar-navigation';
import { openChatWithInput } from '@app/features/chat/ChatWithAgentButton';
import { URL_PARAMS as EMAIL_URL_PARAMS } from '@app/features/email-thread/core/location';
import { projectHostedContent } from '@app/features/projects/project-content';
import type { SerializedSearchParams } from '@app/lib/split-router';
import type {
  SplitContent,
  SplitHandle,
  SplitManager,
} from '@components/app/split-layout/layoutManager';
import {
  type ChatAttachmentMention,
  chatAttachmentMentionToMarkdown,
} from '@core/component/AI/util/chatAttachmentMention';
import { fileTypeToBlockName, itemToBlockName } from '@core/constant/allBlocks';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { getItemPreview } from '@queries/preview/preview';
import { isAccessiblePreviewItem } from '@queries/preview/types';
import { stringToItemType } from '@service-storage/client';
import type { SuggestionActions } from './context/suggestions-source';
import type { Suggestion, SuggestionTarget } from './core/suggestion';
import { forYouSearch } from './for-you-search';

/** The split an suggestion's item opens in, or undefined for items with no view. */
function targetContent(target: SuggestionTarget): SplitContent | undefined {
  const { entityType, entityId, partId } = target;

  if (entityType === 'email_thread') {
    return {
      type: 'email',
      id: entityId,
      params: partId ? { [EMAIL_URL_PARAMS.messageId]: partId } : undefined,
    };
  }

  if (entityType === 'channel') {
    return {
      type: 'channel',
      id: entityId,
      params: partId ? getChannelParams(partId) : undefined,
    };
  }

  if (entityType === 'initiative') {
    return projectHostedContent(entityId, 'overview');
  }

  const block = fileTypeToBlockName(entityType);
  if (block === 'unknown') return undefined;

  return { type: block, id: entityId };
}

type RoutineSuggestionActions = Pick<
  SuggestionActions,
  'reviewRoutine' | 'turnOnRoutine'
>;

/** Opens an item, or the part of it a suggestion is about, in the app's splits. */
export function createItemOpener(
  layout: Pick<SplitManager, 'openWithSplit'>
): (target: SuggestionTarget) => void {
  const openItem = (target: SuggestionTarget) => {
    if (target.entityType === 'scheduled_action') {
      openAgentsPage(layout, 'routines', { routineId: target.entityId });
      return;
    }

    if (target.entityType === 'calendar_event') {
      openCalendarView({ eventId: target.entityId }, { openInNewSplit: true });
      return;
    }

    if (target.entityType === 'document') {
      fireAndForget(openDocument(target.entityId), 'suggestions');
      return;
    }

    const content = targetContent(target);
    if (!content) return;

    layout.openWithSplit(content, { activate: true, preferNewSplit: true });
  };
  /**
   * A document's view depends on its file type, which a suggestion doesn't
   * carry: read it, then open that view. One the person can't read opens as
   * a note, whose view says so.
   */
  const openDocument = async (id: string) => {
    const preview = await getItemPreview({ id, type: 'document' });
    const fileType = isAccessiblePreviewItem(preview)
      ? preview.fileType
      : undefined;
    const block = fileTypeToBlockName(fileType ?? 'md');

    layout.openWithSplit(
      { type: block === 'unknown' ? 'md' : block, id },
      { activate: true, preferNewSplit: true }
    );
  };

  return openItem;
}

/**
 * Opens For you with `suggestion` shown first, on Today or, once it is done,
 * on Done: Today lists only what still waits or runs. As search results do, a
 * For you that another split shows is brought up from the split the open
 * starts in (`splitHandle`, or the active one), so the router's claim yields
 * to it, carrying the suggestion, and it takes the keyboard; asking for a new
 * split would update it without bringing it up or giving it the keyboard.
 * Stacked panes on touch keep opening For you as before.
 */
export function openSuggestion(
  layout: Pick<SplitManager, 'openWithSplit'>,
  suggestion: Pick<Suggestion, 'id' | 'status'>,
  splits: Pick<SplitManager, 'paneShowing' | 'activeSplit'> | undefined,
  splitHandle?: SplitHandle
) {
  const search: SerializedSearchParams =
    suggestion.status === 'done'
      ? { view: ['done'], suggestion: [suggestion.id] }
      : { suggestion: [suggestion.id] };
  const forYou: SplitContent = { type: 'component', id: 'for-you' };
  const openedFrom = splitHandle ?? splits?.activeSplit();
  const yieldsToShown =
    !isTouchDevice() &&
    splits?.paneShowing(forYou, openedFrom?.id) !== undefined;

  layout.openWithSplit(forYou, {
    activate: true,
    preferNewSplit: !yieldsToShown,
    focusShownPane: yieldsToShown,
    search: { [forYouSearch.namespace]: search },
  });
}

/**
 * An item a suggestion is about as the mention chip chat attaches for it, or
 * undefined for a kind with no chip. Its name and a document's file type come
 * from the item's preview, read with the viewer's access; one that can't be
 * read keeps an empty name, which the chip fills in or shows as unavailable.
 */
async function aboutMention(
  target: SuggestionTarget
): Promise<ChatAttachmentMention | undefined> {
  const type =
    target.entityType === 'scheduled_action'
      ? 'routine'
      : stringToItemType(target.entityType);
  if (!type || type === 'foreign' || type === 'agent_session') return;

  // The ternary narrows `type` to the preview's channel or other entity.
  const preview = await getItemPreview(
    type === 'channel'
      ? { id: target.entityId, type }
      : { id: target.entityId, type }
  );
  const item = isAccessiblePreviewItem(preview) ? preview : undefined;
  const blockName = itemToBlockName({
    type,
    fileType: item?.fileType,
    subType: item?.subType,
  });
  // A document whose type can't be read is a note, as opening it shows.
  if (blockName === 'unknown' && type !== 'document') return;

  return {
    documentId: target.entityId,
    documentName: item?.name ?? '',
    blockName: blockName === 'unknown' ? 'md' : blockName,
    ...(item?.channelType ? { channelType: item.channelType } : {}),
    ...(type === 'channel' && target.partId
      ? { blockParams: getChannelParams(target.partId) }
      : {}),
  };
}

/**
 * What a prompt suggestion opens the composer with: the items it is about,
 * as the mention chips chat attaches, then its prompt. A prompt that reads
 * "the attached thread" then names an item the agent can open, and the person
 * sees what goes with it. A background run is sent the same chips
 * (`crates/suggestions/src/domain/item_mentions.rs`).
 */
export async function composerDraft(
  prompt: string,
  about: SuggestionTarget[]
): Promise<string> {
  const mentions = await Promise.all(about.map(aboutMention));
  const chips = mentions
    .filter((mention) => mention !== undefined)
    .map(chatAttachmentMentionToMarkdown);
  if (chips.length === 0) return prompt;

  return `${chips.join(' ')}\n\n${prompt}`;
}

/** A card's actions over the app's splits, composer and routine suggestions. */
export function createSuggestionActions(
  layout: Pick<SplitManager, 'openWithSplit'>,
  routines: RoutineSuggestionActions
): SuggestionActions {
  const openItem = createItemOpener(layout);

  return {
    ...routines,
    openComposer: async (prompt, about) =>
      openChatWithInput(await composerDraft(prompt, about)),
    openItem,
    // A reply draft lives in its thread, which shows it ready to edit.
    openDraft: (draft) =>
      openItem({ entityType: draft.entityType, entityId: draft.entityId }),
  };
}
