import { openDatabaseRow } from '@app/features/block-database/database-route';
import { useCalendarPreferences } from '@app/features/calendar/utils/preferences';
import { calendarMentionOpen } from '@app/features/calendar-view/mention-open-target';
import { calendarMentionTimeLabel } from '@app/features/calendar-view/mention-time-label';
import { openCalendarEventSplit } from '@app/features/calendar-view/open-calendar-event';
import { externalChatApi } from '@app/features/external-chat/queries/production-api';
import { externalChatContent } from '@app/features/external-view/hosted-content';
import { t } from '@app/lib/i18n';
import { URL_PARAMS as CHANNEL_PARAMS } from '@block-channel/constants';
import { useSplitLayout } from '@components/app/split-layout/layout';
import {
  type BlockAlias,
  type BlockName,
  useMaybeBlockId,
  useMaybeBlockName,
} from '@core/block';
import {
  type DocumentPreviewContentProps,
  getMentionsIcon,
  mentionsAccessories,
  PopupPreview,
} from '@core/component/DocumentPreview';
import { DocumentPreviewSheet } from '@core/component/DocumentPreviewSheet';
import { EntityIcon } from '@core/component/EntityIcon';
import { HoverCard } from '@core/component/HoverCard';
import { InlineTaskProperties } from '@core/component/InlineTaskProperties';
import { useItemPreviewData } from '@core/component/ItemPreview';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import {
  itemToBlockName,
  resolveBlockAlias,
  verifyBlockName,
} from '@core/constant/allBlocks';
import { ENABLE_BLOCK_IN_BLOCK } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { canNestBlock } from '@core/orchestrator';
import { useCurrentDay } from '@core/signal/currentDay';
import { formatDate } from '@core/util/date';
import { fireAndForget } from '@core/util/fireAndForget';
import { matches } from '@core/util/match';
import { openInNewSplitForMention } from '@core/util/openInNewSplit';
import { ThrownResultError, thrownResultErrorHasCode } from '@core/util/result';
import { useNativeSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import ArrowsOut from '@icon/system/regular/arrows-out-simple.svg';
import EyeSlashDuo from '@icon/system/regular/eye-slash.svg';
import TrashSimple from '@icon/system/regular/trash-simple.svg';
import WarningIcon from '@icon/system/regular/warning.svg';
import {
  $convertMentionToCard,
  $isDocumentMentionNode,
  DocumentCardNode,
  type DocumentMentionDecoratorProps,
} from '@macro-inc/lexical-core';
import { useExternalChatDetailQuery } from '@queries/external-chats';
import {
  type AccessiblePreviewItem,
  failedReadAccess,
  type ItemEntity,
  isAccessiblePreviewItem,
  isCalendarEventPreviewItem,
  isDatabaseRowPreviewItem,
  type PreviewCalendarEventAccess,
  type PreviewItemNoAccess,
} from '@queries/preview';
import { useDatabaseDetailQuery } from '@queries/storage/databases';
import { useFormDetailQuery } from '@queries/storage/forms';
import { useSystemSkillsQuery } from '@queries/storage/system-skills';
import { blockNameToItemType } from '@service-storage/client';
import { createCallback } from '@solid-primitives/rootless';
import { Button, cn, Skeleton, Tooltip } from '@ui';
import {
  $createTextNode,
  $getNodeByKey,
  COMMAND_PRIORITY_NORMAL,
  type EditorThemeClasses,
  KEY_ENTER_COMMAND,
} from 'lexical';
import type { Accessor, JSX } from 'solid-js';
import {
  createEffect,
  createMemo,
  createSignal,
  Match,
  onCleanup,
  Show,
  Suspense,
  Switch,
  useContext,
} from 'solid-js';
import { match } from 'ts-pattern';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import { useMarkdownHost } from '../../context/MarkdownHostContext';
import { autoRegister, UPDATE_DOCUMENT_NAME_COMMAND } from '../../plugins';
import { openDocument } from '../core/BlockLink';
import { MentionTooltip } from './MentionTooltip';

// Time threshold for showing fallback state for recently created mentions (1 minute)
const RECENT_MENTION_THRESHOLD_MS = 1 * 60 * 1000;

type DocumentMentionProps = DocumentMentionDecoratorProps & {
  /** Dismiss a hosting dialog or sheet after the reference opens a split. */
  onOpened?: () => void;
  /** Host-authorized display data; hover previews still load through the shared query. */
  inlinePreview?: Accessor<AccessiblePreviewItem>;
};

/**
 * Determine if we should use fallback data for a mention due to stale preview cache.
 * This happens when a mention is very recent and the preview API returns does_not_exist
 * (likely due to cache staleness rather than actual deletion).
 */
function shouldUseFallbackForRecentMention(
  previewItem: { loading: boolean; access?: string },
  isRecent: boolean
): boolean {
  return (
    !previewItem.loading && previewItem.access === 'does_not_exist' && isRecent
  );
}

/** A mention's face: an icon and an underlined name, as chips in text show. */
export function MentionContainer(props: {
  icon: JSX.Element;
  text: JSX.Element;
  collapsed?: boolean;
  /** Cut the name to one line. An email's name is a whole subject. */
  singleLine?: boolean;
}) {
  return (
    <span
      class={cn(
        'pointer-events-auto',
        props.singleLine && 'inline-block max-w-full truncate align-bottom'
      )}
    >
      <span class="relative top-[0.125em] size-[1em] inline-flex mx-[0.25em]">
        {props.icon}
      </span>
      <Show when={!props.collapsed}>
        <span class="text-ink underline decoration-current/20 decoration-[max(1px,0.1em)] underline-offset-[0.125em]">
          {props.text}
        </span>
      </Show>
    </span>
  );
}

/**
 * Skill mentions render as `/Skill Name` in the accent color rather than the
 * icon-and-underline pill other document mentions use. Same mention node and
 * data attributes — only the visual differs.
 *
 * Clicking opens the skill document. The listener is a native (`on:click`)
 * one rather than Solid's delegated `onClick`: inside an editable editor
 * Lexical stops click propagation before it reaches the document-level
 * delegation, so skill mentions in the chat input would otherwise be inert.
 * System skills have no document behind them and never open.
 */
function SkillSlashText(props: {
  documentId: string;
  name: string;
  collapsed?: boolean;
  dimmed?: boolean;
  onOpened?: () => void;
}) {
  const systemSkills = useSystemSkillsQuery();
  const openSkill = createCallback((e: MouseEvent) => {
    if (systemSkills.isSystemSkillId(props.documentId)) return;
    // Also keeps the outer mention click handler from opening the skill a
    // second time.
    e.stopPropagation();
    const result = openDocument(
      'skill',
      props.documentId,
      undefined,
      openInNewSplitForMention(e.shiftKey, true)
    );
    if (result && result.status !== 'unavailable') props.onOpened?.();
  });
  return (
    <span
      class="pointer-events-auto mx-1 text-accent"
      classList={{ 'opacity-50': props.dimmed }}
      on:mousedown={(e) => e.preventDefault()}
      on:click={openSkill}
    >
      <span
        data-document-mention="true"
        data-document-id={props.documentId}
        data-block-name="skill"
        data-document-name={props.name}
      >
        /
        <Show when={!props.collapsed}>
          {props.name.replaceAll('\n', ' ').trim()}
        </Show>
      </span>
    </span>
  );
}

/** When a calendar event mention starts, after its name, on the person's clock. */
function CalendarMentionTime(props: {
  event: PreviewCalendarEventAccess['event'];
}) {
  const [calendarPreferences] = useCalendarPreferences();
  const currentDay = useCurrentDay();
  return (
    <Show
      when={calendarMentionTimeLabel(
        props.event.time,
        calendarPreferences.timeFormat,
        currentDay()
      )}
    >
      {(timeLabel) => (
        <span class="text-current/50 text-[0.8em]">{` ${timeLabel()}`}</span>
      )}
    </Show>
  );
}

function MentionAccessories(props: {
  blockName: BlockName | BlockAlias;
  blockParams?: Record<string, string>;
}) {
  const accessories = () =>
    mentionsAccessories(props.blockName as BlockName, props.blockParams ?? {});
  return (
    <span class="relative text-[0.8em] text-current/50 rounded-xs">
      <Show when={accessories()}>
        {(value) => (
          <>
            {` ${value().note ?? ''}`}
            {getMentionsIcon(value().icon)}
          </>
        )}
      </Show>
    </span>
  );
}

function InlinePreview(props: {
  previewData: ReturnType<typeof useItemPreviewData>;
  entity: ItemEntity;
  blockName: BlockName | BlockAlias;
  blockParams: Record<string, string>;
  theme?: EditorThemeClasses;
  collapsed?: boolean;
  documentName?: string;
  createdAt?: number;
  isRecentMention: () => boolean;
  onOpened?: () => void;
}) {
  const { item, ItemEntityIcon, documentProperties } = props.previewData;

  const shouldShowFallback = createMemo(() => {
    return (
      shouldUseFallbackForRecentMention(item(), props.isRecentMention()) &&
      props.documentName
    );
  });
  const isSkill = () => props.blockName === 'skill';

  return (
    <Switch>
      <Match when={item().loading}>
        <Show
          when={isSkill()}
          fallback={
            <MentionContainer
              icon={
                <Show
                  when={props.blockName === 'task'}
                  fallback={
                    <EntityIcon
                      targetType={props.blockName as any}
                      size="fill"
                    />
                  }
                >
                  <TaskStatusIcon size="fill" />
                </Show>
              }
              text={
                <span
                  data-document-mention="true"
                  data-document-id={props.entity.id}
                  data-block-name={props.blockName}
                  data-document-name={props.documentName}
                  class="opacity-50"
                >
                  <Show
                    when={props.documentName}
                    fallback={<MentionNameSkeleton />}
                  >
                    {(name) => name().replaceAll('\n', ' ').trim()}
                  </Show>
                  <MentionAccessories
                    blockName={props.blockName}
                    blockParams={props.blockParams}
                  />
                </span>
              }
              collapsed={props.collapsed}
              singleLine={props.blockName === 'email'}
            />
          }
        >
          <SkillSlashText
            documentId={props.entity.id}
            name={props.documentName ?? ''}
            collapsed={props.collapsed}
            dimmed
            onOpened={props.onOpened}
          />
        </Show>
      </Match>
      <Match when={shouldShowFallback()}>
        <Show
          when={isSkill()}
          fallback={
            <MentionContainer
              icon={
                <Show
                  when={props.blockName === 'task'}
                  fallback={
                    <EntityIcon
                      targetType={props.blockName as any}
                      size="fill"
                    />
                  }
                >
                  <TaskStatusIcon size="fill" />
                </Show>
              }
              text={
                <span
                  data-document-mention="true"
                  data-document-id={props.entity.id}
                  data-block-name={props.blockName}
                  data-document-name={props.documentName}
                >
                  <Show when={props.documentName} fallback="Unknown">
                    {(name) => name().replaceAll('\n', ' ').trim()}
                  </Show>
                  <MentionAccessories
                    blockName={props.blockName}
                    blockParams={props.blockParams}
                  />
                </span>
              }
              collapsed={props.collapsed}
              singleLine={props.blockName === 'email'}
            />
          }
        >
          <SkillSlashText
            documentId={props.entity.id}
            name={props.documentName ?? ''}
            collapsed={props.collapsed}
            onOpened={props.onOpened}
          />
        </Show>
      </Match>
      <Match when={matches(item(), isAccessiblePreviewItem)}>
        {(accessibleItem) => (
          <Show
            when={isSkill()}
            fallback={
              <MentionContainer
                icon={
                  <ItemEntityIcon
                    size="fill"
                    theme={
                      accessibleItem().type !== 'channel' &&
                      props.theme?.['document-mention'] === 'chat-blue'
                        ? 'monochrome'
                        : undefined
                    }
                  />
                }
                text={
                  <span
                    data-document-mention="true"
                    data-document-id={accessibleItem().id}
                    data-block-name={props.blockName}
                    data-document-name={accessibleItem().name}
                  >
                    {accessibleItem().name.replaceAll('\n', ' ').trim()}
                    <Show
                      when={
                        accessibleItem().type === 'call' &&
                        accessibleItem().updatedAt
                      }
                    >
                      {(timeStamp) => {
                        return (
                          <span class="text-current/50 text-[0.8em]">
                            {` ${formatDate(timeStamp(), { showTime: true })}`}
                          </span>
                        );
                      }}
                    </Show>
                    <Show when={matches(item(), isCalendarEventPreviewItem)}>
                      {(calendarItem) => (
                        <CalendarMentionTime event={calendarItem().event} />
                      )}
                    </Show>
                    <MentionAccessories
                      blockName={props.blockName}
                      blockParams={props.blockParams}
                    />
                    <Show when={props.blockName === 'task'}>
                      <Suspense fallback={null}>
                        <InlineTaskProperties
                          taskId={accessibleItem().id}
                          previewProperties={documentProperties()}
                        />
                      </Suspense>
                    </Show>
                  </span>
                }
                collapsed={props.collapsed}
                singleLine={props.blockName === 'email'}
              />
            }
          >
            <SkillSlashText
              documentId={accessibleItem().id}
              name={accessibleItem().name}
              collapsed={props.collapsed}
              onOpened={props.onOpened}
            />
          </Show>
        )}
      </Match>
      <Match when={(item() as PreviewItemNoAccess).access === 'no_access'}>
        <MentionContainer icon={<EyeSlashDuo />} text="No Access" />
      </Match>
      <Match when={(item() as PreviewItemNoAccess).access === 'does_not_exist'}>
        <MentionContainer icon={<TrashSimple />} text="Deleted" />
      </Match>
    </Switch>
  );
}

/** A placeholder's text, by the kind of item to pick ("Missing document"). */
export function missingItemText(kind: string): string {
  return match(kind)
    .with(
      'document',
      'md',
      'pdf',
      'canvas',
      'code',
      'image',
      'write',
      'spreadsheet',
      'video',
      () => t('markdownEditor.missingDocument')
    )
    .with('channel', () => t('markdownEditor.missingChannel'))
    .with('project', () => t('markdownEditor.missingFolder'))
    .with('initiative', () => t('markdownEditor.missingProject'))
    .with('task', () => t('markdownEditor.missingTask'))
    .with('email', 'email_thread', () => t('markdownEditor.missingEmail'))
    .with('chat', () => t('markdownEditor.missingChat'))
    .with('agent', () => t('markdownEditor.missingConversation'))
    .with('company', 'crm_company', () => t('markdownEditor.missingCompany'))
    .with('contact', 'crm_contact', () => t('markdownEditor.missingContact'))
    .with('database', () => t('markdownEditor.missingDatabase'))
    .with('call', () => t('markdownEditor.missingCall'))
    .otherwise(() => t('markdownEditor.missingItem'));
}

/**
 * A placeholder where an item has to be picked (`blockName: "missing"`,
 * its name the item's kind): a routine made from someone's template keeps one
 * for each of their items the viewer can't open. It reads "Missing document"
 * in red, never the author's item, and opens nothing.
 */
function MissingMention(props: { id: string; kind: string }) {
  return (
    <span
      class="pointer-events-auto rounded-sm text-failure"
      data-missing-field={props.id}
      data-document-id={props.id}
    >
      <span class="relative top-[0.125em] mx-[0.25em] inline-flex size-[1em]">
        <WarningIcon />
      </span>
      <span class="underline decoration-dashed decoration-[max(1px,0.1em)] underline-offset-[0.125em]">
        {missingItemText(props.kind)}
      </span>
    </span>
  );
}

export function DocumentMention(props: DocumentMentionProps) {
  if (props.blockName === 'missing')
    return (
      <MissingMention id={props.documentId} kind={props.documentName ?? ''} />
    );
  if (props.blockName === 'routine' || props.blockName === 'automation') {
    return <RoutineMention {...props} />;
  }
  const lexicalWrapper = useContext(LexicalWrapperContext);
  if (lexicalWrapper?.skipPreviewFetch) {
    return <DocumentMentionStatic {...props} />;
  }
  // Only skill mentions need to distinguish built-ins from stored documents.
  // Ordinary mentions must not wait for a once-per-session skills request.
  return (
    <Switch
      fallback={
        <Suspense fallback={<DocumentMentionStatic {...props} />}>
          <DocumentMentionInner {...props} />
        </Suspense>
      }
    >
      <Match when={props.blockName === 'database'}>
        <DatabaseMention {...props} />
      </Match>
      <Match when={props.blockName === 'database_row'}>
        <DatabaseRowMention {...props} />
      </Match>
      <Match when={props.blockName === 'form'}>
        <FormMention {...props} />
      </Match>
      <Match when={props.blockName === 'skill'}>
        <SkillDocumentMention {...props} />
      </Match>
      <Match when={props.blockName === 'external_chat'}>
        <ExternalChatMention {...props} />
      </Match>
    </Switch>
  );
}

/** Whether a mention was made in the last minute; it stops being recent while mounted. */
function createRecentMention(createdAt: number | undefined) {
  const recentForMs = createdAt
    ? createdAt + RECENT_MENTION_THRESHOLD_MS - Date.now()
    : 0;
  const [isRecent, setIsRecent] = createSignal(recentForMs > 0);
  if (recentForMs > 0) {
    const timer = setTimeout(() => setIsRecent(false), recentForMs);
    onCleanup(() => clearTimeout(timer));
  }
  return isRecent;
}

/**
 * A reference that opens its item on click or Enter: its icon and name in
 * the mention chip, without a document preview.
 */
function EntityMentionLink(props: {
  documentId: string;
  blockName: string;
  name: string;
  icon: JSX.Element;
  collapsed?: boolean;
  onOpen: (event: MouseEvent | KeyboardEvent) => void;
}) {
  const open = (event: MouseEvent | KeyboardEvent) => {
    event.preventDefault();
    event.stopPropagation();
    props.onOpen(event);
  };
  return (
    <span
      class="rounded-xs hover:bg-hover focus-visible:outline-2 focus-visible:outline-ink/30"
      role="link"
      tabIndex={0}
      on:mousedown={(event) => event.preventDefault()}
      on:click={open}
      onKeyDown={(event) => {
        if (event.key === 'Enter') open(event);
      }}
    >
      <MentionContainer
        icon={props.icon}
        collapsed={props.collapsed}
        text={
          <span
            data-document-mention="true"
            data-document-id={props.documentId}
            data-block-name={props.blockName}
            data-document-name={props.name}
          >
            {props.name}
          </span>
        }
      />
    </span>
  );
}

/** How an unavailable reference reads: `Deleted` or `No Access`. */
function UnavailableMentionChip(props: {
  access: PreviewItemNoAccess['access'];
  collapsed?: boolean;
}) {
  return (
    <Show
      when={props.access === 'no_access'}
      fallback={
        <MentionContainer
          icon={<TrashSimple />}
          text="Deleted"
          collapsed={props.collapsed}
        />
      }
    >
      <MentionContainer
        icon={<EyeSlashDuo />}
        text="No Access"
        collapsed={props.collapsed}
      />
    </Show>
  );
}

/**
 * A database, form or routine reference whose item is gone or hidden from the
 * viewer. It reads `Deleted` or `No Access` like any other unavailable
 * reference, and clicking it keeps the item's card open (a tap opens the card
 * as a sheet) instead of opening anything.
 */
function UnavailableMention(props: {
  access: PreviewItemNoAccess['access'];
  documentInfo: DocumentPreviewContentProps['documentInfo'];
  collapsed?: boolean;
}) {
  const [previewCardOpen, setPreviewCardOpen] = createSignal(false);
  const [previewSheetOpen, setPreviewSheetOpen] = createSignal(false);
  const open = (event: MouseEvent | KeyboardEvent) => {
    event.preventDefault();
    event.stopPropagation();
    if (isTouchDevice()) setPreviewSheetOpen(true);
    else setPreviewCardOpen(true);
  };
  return (
    <>
      <Show when={isTouchDevice()}>
        <DocumentPreviewSheet
          open={previewSheetOpen()}
          onOpenChange={setPreviewSheetOpen}
          documentInfo={props.documentInfo}
        />
      </Show>
      <HoverCard
        open={previewCardOpen()}
        onOpenChange={setPreviewCardOpen}
        keepOpenOnTriggerPress
        trigger={
          <span
            class="rounded-xs hover:bg-hover focus-visible:outline-2 focus-visible:outline-ink/30"
            role="link"
            tabIndex={0}
            on:mousedown={(event) => event.preventDefault()}
            on:click={open}
            onKeyDown={(event) => {
              if (event.key === 'Enter') open(event);
            }}
          >
            <UnavailableMentionChip
              access={props.access}
              collapsed={props.collapsed}
            />
          </span>
        }
        content={
          <PopupPreview
            mouseEnter={() => {}}
            mouseLeave={() => {}}
            documentInfo={props.documentInfo}
          />
        }
      />
    </>
  );
}

/**
 * How a database or form reference reads once its detail read fails, or
 * nothing while it keeps the chip it loaded: a refetch that fails for any
 * reason but the item being gone leaves the loaded chip on screen.
 */
function detailUnavailable(detail: {
  isError: boolean;
  error: unknown;
  dataUpdatedAt: number;
}): PreviewItemNoAccess['access'] | undefined {
  if (!detail.isError) return undefined;
  const access =
    detail.error instanceof ThrownResultError
      ? failedReadAccess(detail.error.errors)
      : 'no_access';
  if (detail.dataUpdatedAt > 0 && access !== 'does_not_exist') return undefined;
  return access;
}

function RoutineMention(props: DocumentMentionProps) {
  const lexicalWrapper = useContext(LexicalWrapperContext);
  if (lexicalWrapper?.skipPreviewFetch) return <RoutineLink {...props} />;
  return <PreviewedRoutineMention {...props} />;
}

function PreviewedRoutineMention(props: DocumentMentionProps) {
  const { item } = useItemPreviewData(() => ({
    id: props.documentId,
    type: 'routine',
  }));
  const isRecentMention = createRecentMention(props.createdAt);
  // A routine made in the last minute can briefly preview as missing; it
  // still opens rather than reading as deleted.
  const unavailable = () => {
    const i = item();
    if (i.loading || i.access === 'access') return undefined;
    if (i.access === 'does_not_exist' && isRecentMention()) return undefined;
    return i.access;
  };
  // A pasted routine link carries no label; name it from the routine's read.
  const resolvedName = () => {
    const i = item();
    if (i.loading || i.access !== 'access') return undefined;
    return i.name;
  };
  // Save that name on the node too, so the sent message carries it. Like a
  // label picked from the mention menu, it is kept from then on.
  const editor = useContext(LexicalWrapperContext)?.editor;
  createEffect(() => {
    const name = resolvedName()?.trim();
    if (!name || props.documentName) return;
    const documentId = props.documentId;
    setTimeout(() => {
      editor?.dispatchCommand(UPDATE_DOCUMENT_NAME_COMMAND, {
        [documentId]: name,
      });
    });
  });
  return (
    <Show
      when={unavailable()}
      fallback={<RoutineLink {...props} resolvedName={resolvedName()} />}
    >
      {(access) => (
        <UnavailableMention
          access={access()}
          collapsed={props.collapsed}
          documentInfo={{
            id: props.documentId,
            type: 'routine',
            params: {},
            isOpenable: true,
          }}
        />
      )}
    </Show>
  );
}

/**
 * Routine references use their saved label, else the routine's own name;
 * routines have no hover preview.
 */
function RoutineLink(props: DocumentMentionProps & { resolvedName?: string }) {
  const name = () =>
    props.documentName?.replaceAll('\n', ' ').trim() ||
    props.resolvedName?.replaceAll('\n', ' ').trim() ||
    'Routine';
  const open = (event: MouseEvent | KeyboardEvent) => {
    event.preventDefault();
    event.stopPropagation();
    const result = openDocument(
      'routine',
      props.documentId,
      undefined,
      openInNewSplitForMention(event.shiftKey, true)
    );
    if (result && result.status !== 'unavailable') props.onOpened?.();
  };
  return (
    <Tooltip label={name()} as="span" disabled={!props.collapsed}>
      <span
        class="rounded-xs hover:bg-hover focus-visible:outline-2 focus-visible:outline-ink/30"
        role="link"
        aria-label={name()}
        tabIndex={0}
        on:mousedown={(event) => event.preventDefault()}
        on:click={open}
        onKeyDown={(event) => {
          if (event.key === 'Enter') open(event);
        }}
      >
        <DocumentMentionStatic {...props} documentName={name()} />
      </span>
    </Tooltip>
  );
}

/** Databases have their own permission-checked metadata, not a document preview. */
function DatabaseMention(props: DocumentMentionProps) {
  const rowId = () => props.blockParams?.rowId;
  return (
    <Show when={rowId()} fallback={<DatabaseOnlyMention {...props} />}>
      {(id) => <DatabaseRowLinkMention {...props} rowId={id()} />}
    </Show>
  );
}

function DatabaseOnlyMention(props: DocumentMentionProps) {
  const wrapper = useContext(LexicalWrapperContext);
  const [editable, setEditable] = createSignal(
    wrapper?.editor.isEditable() ?? false
  );
  if (wrapper)
    onCleanup(
      wrapper.editor.registerEditableListener((value) => {
        setEditable(value);
      })
    );
  const detail = useDatabaseDetailQuery(() => props.documentId);
  const name = () =>
    detail.isSuccess ? detail.data.database.name : 'Database';
  const unavailable = (): PreviewItemNoAccess['access'] | undefined => {
    if (!detail.isError) return;
    const error = detail.error;
    if (
      thrownResultErrorHasCode(error, 'UNAUTHORIZED') ||
      thrownResultErrorHasCode(error, 'FORBIDDEN')
    )
      return 'no_access';
    if (
      thrownResultErrorHasCode(error, 'NOT_FOUND') ||
      thrownResultErrorHasCode(error, 'GONE')
    )
      return 'does_not_exist';
  };
  const expand = (event: MouseEvent) => {
    event.preventDefault();
    event.stopPropagation();
    if (!wrapper?.editor.isEditable() || !wrapper.isInteractable()) return;
    wrapper.editor.update(() => {
      const node = $getNodeByKey(props.key);
      if ($isDocumentMentionNode(node)) $convertMentionToCard(node);
    });
  };
  return (
    <span class="inline-flex items-baseline gap-1">
      <Show
        when={unavailable()}
        fallback={
          <EntityMentionLink
            documentId={props.documentId}
            blockName="database"
            name={name() || 'Database'}
            icon={
              <EntityIcon
                targetType="database"
                appearance={
                  detail.isSuccess ? detail.data.database.appearance : undefined
                }
                size="fill"
              />
            }
            collapsed={props.collapsed}
            onOpen={(event) => {
              const result = openDocument(
                'database',
                props.documentId,
                props.blockParams,
                openInNewSplitForMention(event.shiftKey, true)
              );
              if (result && result.status !== 'unavailable') props.onOpened?.();
            }}
          />
        }
      >
        {(access) => (
          <UnavailableMention
            access={access()}
            collapsed={props.collapsed}
            documentInfo={{
              id: props.documentId,
              type: 'database',
              params: props.blockParams ?? {},
              isOpenable: true,
            }}
          />
        )}
      </Show>
      <Show
        when={
          editable() &&
          wrapper?.isInteractable() &&
          unavailable() !== 'does_not_exist'
        }
      >
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label="Expand database"
          tooltip="Expand database"
          on:mousedown={(event) => event.preventDefault()}
          on:click={expand}
        >
          <ArrowsOut class="size-3.5" />
        </Button>
      </Show>
    </span>
  );
}

function databaseRowContextLabel(
  databaseName?: string | null,
  tableName?: string | null
): string | undefined {
  const parts = [databaseName, tableName]
    .map((part) => part?.trim())
    .filter((part): part is string => Boolean(part));
  return parts.length > 0 ? parts.join(' / ') : undefined;
}

/**
 * A database link with a `rowId` query param (such as a pasted row URL or an
 * agent reply): hydrates the row to show its title and opens directly to it,
 * falling back to the database name while loading or if the row was deleted.
 */
function DatabaseRowLinkMention(
  props: DocumentMentionProps & { rowId: string }
) {
  const { openWithSplit } = useSplitLayout();
  const detail = useDatabaseDetailQuery(() => props.documentId);
  const { item } = useItemPreviewData(
    () => ({ id: props.rowId, type: 'database_row' }),
    props.inlinePreview
  );
  const rowPreview = () => {
    const current = item();
    return isDatabaseRowPreviewItem(current) &&
      current.databaseId === props.documentId &&
      current.tableId
      ? current
      : undefined;
  };
  const unavailable = () => {
    const dbDenied = detailUnavailable(detail);
    if (dbDenied) return dbDenied;
    const current = item();
    if (
      !current.loading &&
      (current.access === 'no_access' || current.access === 'does_not_exist') &&
      !detail.isSuccess &&
      !detail.isPending
    ) {
      return current.access;
    }
    return undefined;
  };
  const isAuthorizing = () => !rowPreview() && detail.isPending;
  const displayName = () => {
    const row = rowPreview();
    if (row) return row.name.replaceAll('\n', ' ').trim() || 'Untitled row';
    const fallback = detail.isSuccess
      ? detail.data.database.name?.replaceAll('\n', ' ').trim() ||
        props.documentName?.replaceAll('\n', ' ').trim()
      : '';
    return fallback || 'Database';
  };
  const appearance = () =>
    rowPreview()?.appearance ??
    (detail.isSuccess ? detail.data.database.appearance : undefined);
  const contextLabel = () => {
    const row = rowPreview();
    return databaseRowContextLabel(
      row?.databaseName ??
        (detail.isSuccess ? detail.data.database.name : null),
      row?.tableName
    );
  };
  const open = (event: MouseEvent | KeyboardEvent) => {
    const newSplit = openInNewSplitForMention(event.shiftKey, true);
    const row = rowPreview();
    if (row && row.databaseId && row.tableId) {
      const result = openDatabaseRow(
        openWithSplit,
        {
          databaseId: row.databaseId,
          tableId: row.tableId,
          viewId: props.blockParams?.viewId,
          rowId: row.id,
        },
        { newSplit }
      );
      if (result && result.status !== 'unavailable') props.onOpened?.();
      return;
    }
    if (props.documentId && props.blockParams?.tableId) {
      const result = openDatabaseRow(
        openWithSplit,
        {
          databaseId: props.documentId,
          tableId: props.blockParams.tableId,
          viewId: props.blockParams.viewId,
          rowId: props.rowId,
        },
        { newSplit }
      );
      if (result && result.status !== 'unavailable') props.onOpened?.();
      return;
    }
    const result = openDocument(
      'database',
      props.documentId,
      props.blockParams,
      newSplit
    );
    if (result && result.status !== 'unavailable') props.onOpened?.();
  };
  return (
    <Switch>
      <Match when={unavailable()}>
        {(access) => (
          <UnavailableMention
            access={access()}
            collapsed={props.collapsed}
            documentInfo={{
              id: props.documentId,
              type: 'database',
              params: props.blockParams ?? {},
              isOpenable: true,
            }}
          />
        )}
      </Match>
      <Match when={isAuthorizing()}>
        <MentionContainer
          icon={<EntityIcon targetType="database_row" size="fill" />}
          collapsed={props.collapsed}
          text={
            <span
              data-document-mention="true"
              data-document-id={props.documentId}
              data-block-name="database"
              class="opacity-50"
            >
              <MentionNameSkeleton />
            </span>
          }
        />
      </Match>
      <Match when={true}>
        <Tooltip
          label={contextLabel() ?? displayName()}
          as="span"
          disabled={!props.collapsed && !contextLabel()}
        >
          <EntityMentionLink
            documentId={props.documentId}
            blockName="database"
            name={displayName()}
            icon={
              <EntityIcon
                targetType={rowPreview() ? 'database_row' : 'database'}
                appearance={appearance()}
                size="fill"
              />
            }
            collapsed={props.collapsed}
            onOpen={open}
          />
        </Tooltip>
      </Match>
    </Switch>
  );
}

/**
 * A direct database row mention (`blockName: "database_row"`, `documentId` = `rowId`):
 * hydrates the row via GraphQL Soup preview, renders its title + icon, and opens the
 * row directly in its parent database.
 */
function DatabaseRowMention(props: DocumentMentionProps) {
  const { openWithSplit } = useSplitLayout();
  const { item } = useItemPreviewData(
    () => ({ id: props.documentId, type: 'database_row' }),
    props.inlinePreview
  );
  const isRecentMention = createRecentMention(props.createdAt);
  const editor = useContext(LexicalWrapperContext)?.editor;
  createEffect(() => {
    const current = item();
    if (!isDatabaseRowPreviewItem(current)) return;
    const label = current.rawName.trim();
    if (!label || props.documentName) return;
    const documentId = props.documentId;
    setTimeout(() => {
      editor?.dispatchCommand(UPDATE_DOCUMENT_NAME_COMMAND, {
        [documentId]: label,
      });
    });
  });

  return (
    <Switch>
      <Match when={item().loading}>
        <MentionContainer
          icon={<EntityIcon targetType="database_row" size="fill" />}
          collapsed={props.collapsed}
          text={
            <span
              data-document-mention="true"
              data-document-id={props.documentId}
              data-block-name="database_row"
              data-document-name={props.documentName}
              class="opacity-50"
            >
              <Show
                when={props.documentName}
                fallback={<MentionNameSkeleton />}
              >
                {(name) => name().replaceAll('\n', ' ').trim()}
              </Show>
            </span>
          }
        />
      </Match>
      <Match when={matches(item(), isDatabaseRowPreviewItem)}>
        {(row) => {
          const displayName = () =>
            row().name.replaceAll('\n', ' ').trim() || 'Untitled row';
          const contextLabel = () =>
            databaseRowContextLabel(row().databaseName, row().tableName);
          return (
            <Tooltip
              label={contextLabel() ?? displayName()}
              as="span"
              disabled={!props.collapsed && !contextLabel()}
            >
              <EntityMentionLink
                documentId={row().id}
                blockName="database_row"
                name={displayName()}
                icon={
                  <EntityIcon
                    targetType="database_row"
                    appearance={row().appearance}
                    size="fill"
                  />
                }
                collapsed={props.collapsed}
                onOpen={(event) => {
                  const current = row();
                  if (!current.databaseId || !current.tableId) return;
                  const result = openDatabaseRow(
                    openWithSplit,
                    {
                      databaseId: current.databaseId,
                      tableId: current.tableId,
                      rowId: current.id,
                    },
                    { newSplit: openInNewSplitForMention(event.shiftKey, true) }
                  );
                  if (result && result.status !== 'unavailable')
                    props.onOpened?.();
                }}
              />
            </Tooltip>
          );
        }}
      </Match>
      <Match
        when={
          shouldUseFallbackForRecentMention(item(), isRecentMention()) &&
          props.documentName
        }
      >
        <MentionContainer
          icon={<EntityIcon targetType="database_row" size="fill" />}
          collapsed={props.collapsed}
          text={
            <span
              data-document-mention="true"
              data-document-id={props.documentId}
              data-block-name="database_row"
              data-document-name={props.documentName}
            >
              {props.documentName?.replaceAll('\n', ' ').trim()}
            </span>
          }
        />
      </Match>
      <Match
        when={
          !item().loading &&
          ((item() as PreviewItemNoAccess).access === 'no_access' ||
            (item() as PreviewItemNoAccess).access === 'does_not_exist')
        }
      >
        <UnavailableMentionChip
          access={(item() as PreviewItemNoAccess).access}
          collapsed={props.collapsed}
        />
      </Match>
    </Switch>
  );
}

/**
 * A form: its icon and name, from its own detail, which respondents can read.
 * Opens for every recipient; the forms flag gates authoring only.
 */
function FormMention(props: DocumentMentionProps) {
  const detail = useFormDetailQuery(() => props.documentId);
  const name = () =>
    detail.isSuccess ? detail.data.form.name : props.documentName;
  return (
    <Show
      when={detailUnavailable(detail)}
      fallback={
        <EntityMentionLink
          documentId={props.documentId}
          blockName="form"
          name={name() || 'Form'}
          icon={
            <EntityIcon
              targetType="form"
              appearance={
                detail.isSuccess ? detail.data.form.appearance : undefined
              }
              size="fill"
            />
          }
          collapsed={props.collapsed}
          onOpen={(event) => {
            const result = openDocument(
              'form',
              props.documentId,
              props.blockParams,
              openInNewSplitForMention(event.shiftKey, true)
            );
            if (result && result.status !== 'unavailable') props.onOpened?.();
          }}
        />
      }
    >
      {(access) => (
        <UnavailableMention
          access={access()}
          collapsed={props.collapsed}
          documentInfo={{
            id: props.documentId,
            type: 'form',
            params: props.blockParams ?? {},
            isOpenable: true,
          }}
        />
      )}
    </Show>
  );
}

/**
 * An external chat: not a previewable document, so it shows its name and opens
 * inside External; a viewer the chat isn't shared with sees it as
 * unavailable.
 */
function ExternalChatMention(props: DocumentMentionProps) {
  const { openWithSplit } = useSplitLayout();
  const userId = useUserId();
  const detail = useExternalChatDetailQuery(
    externalChatApi,
    () => userId() ?? '',
    () => props.documentId
  );
  const name = () => (detail.isSuccess ? detail.data.name : props.documentName);
  return (
    <Show
      when={detailUnavailable(detail)}
      fallback={
        <EntityMentionLink
          documentId={props.documentId}
          blockName="external_chat"
          name={name() || 'External chat'}
          icon={
            <EntityIcon
              targetType="external_chat"
              provider={detail.isSuccess ? detail.data.provider : undefined}
              size="fill"
            />
          }
          collapsed={props.collapsed}
          onOpen={(event) => {
            const result = openWithSplit(
              externalChatContent(props.documentId),
              {
                preferNewSplit: openInNewSplitForMention(event.shiftKey, true),
              }
            );
            if (result && result.status !== 'unavailable') props.onOpened?.();
          }}
        />
      }
    >
      {(access) => (
        <UnavailableMentionChip access={access()} collapsed={props.collapsed} />
      )}
    </Show>
  );
}

function SkillDocumentMention(props: DocumentMentionProps) {
  const systemSkills = useSystemSkillsQuery();
  return (
    <Switch>
      <Match when={systemSkills.getSystemSkill(props.documentId)}>
        {(skill) => <SystemSkillMention name={skill().name} {...props} />}
      </Match>
      {/* Until the (once-per-session) system skill list arrives, ids can't be
          classified — render from the stored name so a system skill never
          flashes the preview service's "Deleted" state. */}
      <Match when={systemSkills.query.isPending}>
        <DocumentMentionStatic {...props} />
      </Match>
      <Match when={true}>
        <Suspense fallback={<DocumentMentionStatic {...props} />}>
          <DocumentMentionInner {...props} />
        </Suspense>
      </Match>
    </Switch>
  );
}

/**
 * Mention pill for a built-in system skill. System skills are static strings
 * in code, not documents, so there is nothing to preview-fetch and nothing to
 * open — the pill never navigates.
 */
function SystemSkillMention(props: DocumentMentionProps & { name: string }) {
  return (
    <SkillSlashText
      documentId={props.documentId}
      name={props.name}
      collapsed={props.collapsed}
      onOpened={props.onOpened}
    />
  );
}

/** A mention's name before its preview loads, inline in the text. */
function MentionNameSkeleton() {
  return (
    <Skeleton.Root
      label={t('documentLoading.preview')}
      class="inline-flex align-middle"
    >
      <Skeleton.Line size="sm" class="w-[8ch]" />
    </Skeleton.Root>
  );
}

/** Lightweight mention display that skips all backend fetches. */
export function DocumentMentionStatic(props: DocumentMentionProps) {
  if (props.blockName === 'missing') {
    return (
      <MissingMention id={props.documentId} kind={props.documentName ?? ''} />
    );
  }
  if (props.blockName === 'skill') {
    return (
      <SkillSlashText
        documentId={props.documentId}
        name={props.documentName ?? ''}
        collapsed={props.collapsed}
        onOpened={props.onOpened}
      />
    );
  }
  const name = () => {
    if (props.blockName === 'database') return 'Database';
    const trimmed = props.documentName?.replaceAll('\n', ' ').trim();
    if (props.blockName === 'routine' || props.blockName === 'automation') {
      return trimmed || 'Routine';
    }
    return trimmed;
  };
  return (
    <span class="relative">
      <span class="size-full py-[0.125em] cursor-default rounded-xs">
        <MentionContainer
          icon={
            <Show
              when={props.blockName === 'task'}
              fallback={<EntityIcon targetType={props.blockName} size="fill" />}
            >
              <TaskStatusIcon size="fill" />
            </Show>
          }
          collapsed={props.collapsed}
          singleLine={props.blockName === 'email'}
          text={
            <span
              data-document-mention="true"
              data-document-id={props.documentId}
              data-block-name={props.blockName}
              data-document-name={name()}
            >
              <Show when={name()} fallback={<MentionNameSkeleton />}>
                {(value) => value()}
              </Show>
              <MentionAccessories
                blockName={verifyBlockName(props.blockName)}
                blockParams={props.blockParams}
              />
            </span>
          }
        />
      </span>
    </span>
  );
}

function DocumentMentionInner(props: DocumentMentionProps) {
  const currentBlockId = useMaybeBlockId();
  const currentBlockName = useMarkdownHost() ?? useMaybeBlockName();

  const lexicalWrapper = useContext(LexicalWrapperContext);
  const editor = lexicalWrapper?.editor;
  const selection = () => lexicalWrapper?.selection;

  const [isCollapsed, setIsCollapsed] = createSignal<boolean>(
    props.collapsed ?? false
  );

  const isCollapsable = createMemo(() => {
    return lexicalWrapper?.isInteractable() ?? false;
  });

  // Check if this is a recently created mention that we should show fallback for.
  // It stops being recent while mounted, so a chip for an event deleted in the
  // meantime then reads and opens as deleted without a remount.
  const isRecentMention = createRecentMention(props.createdAt);

  const showEmbedOption = createMemo(() => {
    if (!lexicalWrapper?.isInteractable()) return false;
    if (!lexicalWrapper?.editor.hasNode(DocumentCardNode)) return false;
    return true;
  });

  const isEmbeddable = createMemo(() => {
    if (!ENABLE_BLOCK_IN_BLOCK) return false;
    const blockName = verifyBlockName(props.blockName);
    return canNestBlock(resolveBlockAlias(blockName), currentBlockName);
  });

  const itemEntity = (): ItemEntity => {
    const previewType = blockNameToItemType(verifyBlockName(props.blockName));
    const baseEntity = {
      id: props.documentId,
      type: previewType,
    };
    if (
      previewType === 'channel' &&
      props.blockParams &&
      CHANNEL_PARAMS.message in props.blockParams
    ) {
      return {
        ...baseEntity,
        messageId: props.blockParams[CHANNEL_PARAMS.message],
      };
    }
    return baseEntity;
  };

  const previewData = useItemPreviewData(itemEntity, props.inlinePreview);
  const { item } = previewData;

  const isSelectedAsNode = createMemo(() => {
    const sel = selection();
    if (!sel) return false;
    return sel.type === 'node' && sel.nodeKeys.has(props.key);
  });

  const resolvedBlockName = createMemo(() => {
    const i = item();
    if (!i.loading && i.access === 'access') {
      // NOTE: this is a hack around invalid "unknown" fallback
      const resolved = itemToBlockName(i);
      if (resolved && resolved !== 'unknown') return resolved;
    }
    return props.blockName;
  });

  const [previewCardOpen, setPreviewCardOpen] = createSignal(false);
  const [previewTrigger, setPreviewTrigger] = createSignal<HTMLElement>();
  const [previewSheetOpen, setPreviewSheetOpen] = createSignal(false);

  // An event's card holds what can be done with the meeting (Ask to join,
  // Add to calendar, Join), which a keyboard has to reach too.
  const previewTakesKeyboard =
    !editor &&
    !isTouchDevice() &&
    verifyBlockName(props.blockName) === 'calendar';

  const calendarOpen = createMemo(() =>
    verifyBlockName(props.blockName) === 'calendar'
      ? calendarMentionOpen(
          item(),
          props.documentId,
          props.blockParams?.occurrenceKey
        )
      : undefined
  );

  // A deleted or inaccessible item has nothing to open. A just-created
  // mention can briefly preview as missing; it still opens rather than
  // reading as deleted.
  const isUnavailable = () => {
    const i = item();
    if (i.loading) return false;
    return (
      i.access === 'no_access' ||
      (i.access === 'does_not_exist' && !isRecentMention())
    );
  };
  const showsPreviewOnOpen = () =>
    calendarOpen()?.kind === 'read_only' || isUnavailable();

  const open = createCallback((e: MouseEvent | KeyboardEvent | null) => {
    // The calendar is a singleton block: open it aimed at the viewer's own
    // copy of the meeting. A meeting shared through the channel but absent
    // from the viewer's calendars, like any item that is gone or hidden from
    // the viewer, has nothing to open, so its preview card is shown instead,
    // as a sheet on touch devices.
    if (showsPreviewOnOpen()) {
      if (isTouchDevice()) setPreviewSheetOpen(true);
      else setPreviewCardOpen(true);
      return;
    }
    const target = calendarOpen();
    if (target?.kind === 'calendar') {
      fireAndForget(
        (async () => {
          const opened = await openCalendarEventSplit({
            ...target.target,
            openInNewSplit: openInNewSplitForMention(e?.shiftKey, e != null),
          });
          if (opened) props.onOpened?.();
        })(),
        'document-mention'
      );
      return;
    }
    const result = openDocument(
      resolvedBlockName(),
      props.documentId,
      props.blockParams,
      openInNewSplitForMention(e?.shiftKey, e != null)
    );
    if (result && result.status !== 'unavailable') props.onOpened?.();
  });

  if (editor) {
    autoRegister(
      editor.registerCommand(
        KEY_ENTER_COMMAND,
        (e) => {
          if (isSelectedAsNode()) {
            open(e);
            return true;
          }
          return false;
        },
        COMMAND_PRIORITY_NORMAL
      )
    );
  }

  // The internal model of the LexicalNode needs the fresh state of the document
  // name for serialization.
  createEffect(() => {
    const i = item();
    if (i.loading) return;
    if (i.access === 'access') {
      setTimeout(() => {
        editor?.dispatchCommand(UPDATE_DOCUMENT_NAME_COMMAND, {
          [props.documentId]: i.name,
        });
      });
    } else if (i.access === 'no_access') {
      setTimeout(() => {
        editor?.dispatchCommand(UPDATE_DOCUMENT_NAME_COMMAND, {
          [props.documentId]: 'No Access',
        });
      });
    } else if (i.access === 'does_not_exist') {
      // Don't update to "Deleted" if this is a recent mention
      if (!isRecentMention()) {
        setTimeout(() => {
          editor?.dispatchCommand(UPDATE_DOCUMENT_NAME_COMMAND, {
            [props.documentId]: 'Deleted',
          });
        });
      }
    }
  });

  const deleteMention = () => {
    editor?.update(() => {
      const node = $getNodeByKey(props.key);
      if (!$isDocumentMentionNode(node)) return false;
      node.remove();
      return true;
    });
  };

  const convertToText = (link: string) => {
    editor?.update(() => {
      const node = $getNodeByKey(props.key);
      if (!$isDocumentMentionNode(node)) return;
      node.replace($createTextNode(link));
    });
  };

  const convertToCard = () => {
    if (!editor) return;
    editor.update(() => {
      const node = $getNodeByKey(props.key);
      if (!$isDocumentMentionNode(node)) return false;
      $convertMentionToCard(node);
      return true;
    });
  };

  // Native listeners: inside an editable editor (the agent and chat
  // composers) the shell stops click propagation before Solid's delegated
  // handlers run, which left the chip inert there.
  const openIfReady = (e: MouseEvent | KeyboardEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const i = item();
    if (
      isUnavailable() ||
      (!i.loading &&
        (i.access === 'access' ||
          shouldUseFallbackForRecentMention(i, isRecentMention())))
    ) {
      open(e);
    }
  };
  const navHandlers =
    useNativeSplitNavigationHandler<HTMLSpanElement>(openIfReady);

  // One set of preview props for the hover card and the touch sheet.
  const previewContentProps: DocumentPreviewContentProps = {
    onOpened: () => props.onOpened?.(),
    get delete() {
      return editor?.isEditable() ? deleteMention : undefined;
    },
    get convertToText() {
      return editor?.isEditable() ? convertToText : undefined;
    },
    get collapseInfo() {
      return {
        isCollapsed: isCollapsed(),
        isCollapsable: isCollapsable(),
        handleCollapse: () => {
          const state = !isCollapsed();
          setIsCollapsed(state);
          editor?.update(() => {
            const node = $getNodeByKey(props.key);
            if ($isDocumentMentionNode(node)) {
              node.setCollapsed(state);
            }
          });
        },
      };
    },
    get documentInfo() {
      return {
        id: props.documentId,
        name: shouldUseFallbackForRecentMention(item(), isRecentMention())
          ? props.documentName
          : undefined,
        type: verifyBlockName(props.blockName),
        params: props.blockParams ?? {},
        isOpenable: currentBlockId !== props.documentId,
      };
    },
    get previewInfo() {
      return {
        isPreviewable: isEmbeddable(),
        showPreview: showEmbedOption(),
        handlePreviewToggle: convertToCard,
      };
    },
    get useFallbackData() {
      return shouldUseFallbackForRecentMention(item(), isRecentMention());
    },
  };

  return (
    <>
      {/* The sheet stays up once open, so a share the viewer adds or is
          invited to meanwhile shows it is on their calendar in place. */}
      <Show
        when={isTouchDevice() && (showsPreviewOnOpen() || previewSheetOpen())}
      >
        <DocumentPreviewSheet
          open={previewSheetOpen()}
          onOpenChange={setPreviewSheetOpen}
          {...previewContentProps}
        />
      </Show>
      <HoverCard
        open={previewCardOpen()}
        onOpenChange={setPreviewCardOpen}
        keepOpenOnTriggerPress={showsPreviewOnOpen()}
        triggerRef={setPreviewTrigger}
        keyboard={previewTakesKeyboard}
        triggerOnClick={editor ? undefined : openIfReady}
        // A modal makes previews outside its content inert.
        portalMount={
          previewTrigger()?.closest<HTMLElement>('[role="dialog"]') ?? undefined
        }
        triggerOnKeyDown={
          editor
            ? undefined
            : (event) => {
                if (event.key === 'Enter') openIfReady(event);
              }
        }
        triggerClass={editor ? undefined : 'rounded-xs focus-visible:bg-active'}
        trigger={
          <span class="relative">
            <span
              class="size-full py-[0.125em] cursor-default rounded-xs hover:bg-hover focus:bg-active"
              classList={{
                'bg-active text-ink': isSelectedAsNode(),
              }}
              style={{
                'user-select': 'inherit',
              }}
              {...navHandlers}
            >
              <Switch>
                <Match when={item()}>
                  <InlinePreview
                    previewData={previewData}
                    entity={itemEntity()}
                    blockName={verifyBlockName(props.blockName)}
                    blockParams={props.blockParams || {}}
                    theme={props.theme}
                    collapsed={isCollapsed()}
                    documentName={props.documentName}
                    createdAt={props.createdAt}
                    isRecentMention={isRecentMention}
                    onOpened={props.onOpened}
                  />
                </Match>
              </Switch>
            </span>
            <MentionTooltip show={isSelectedAsNode()} text="Open" />
          </span>
        }
        content={
          <PopupPreview
            mouseEnter={() => {}}
            mouseLeave={() => {}}
            {...previewContentProps}
          />
        }
      />
    </>
  );
}
