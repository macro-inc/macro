import './ListEntity.css';
import { useMaybeSoupView } from '@app/features/next-soup/soup-view/soup-view-context';
import {
  SwipableRow,
  SwipableRowContext,
} from '@components/app/mobile/SwipableRow';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { stackNotifications } from '@notifications';
import { enqueueDocumentWakeup, isWakeableDocument } from '@queries/preview';
import {
  getStreamState,
  subscribeToStreamState,
} from '@service-connection/stream-events';
import { mergeRefs } from '@solid-primitives/refs';
import { cn } from '@ui';
import {
  children,
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  Match,
  Show,
  Switch,
  useContext,
} from 'solid-js';
import { Entity } from '../entity';
import type { EntityRowConfig } from '../extractors-notification';
import { EntityReferenceProperties } from '../extractors-property/entity-reference-properties';
import {
  isHitSnippetComplete,
  isHitSnippetEntity,
} from '../extractors-search/snippet-entity';
import { isChannelEntity, isEmailEntity } from '../types/entity';
import { isWithNotification } from '../types/notification';
import { isSearchEntity } from '../types/search';
import { createEntityDraggable } from '../utils/draggable';
import { unreadFilterFn } from '../utils/filter';
import {
  filterNotDoneNotifications,
  filterValidNotifications,
} from '../utils/notification';
import { useIsShared } from '../utils/shared';
import { usesCompactEmailRow } from './list-entity/email-row-layout';
import { NarrowCondensedLayout } from './list-entity/narrow-condensed-layout';
import { NarrowEmailLayout } from './list-entity/narrow-email-layout';
import { NarrowInboxLayout } from './list-entity/narrow-inbox-layout';
import { NarrowLayout } from './list-entity/narrow-layout';
import { NarrowSingleLineLayout } from './list-entity/narrow-single-line-layout';
import { SOUP_ROW_CLASS } from './list-entity/row-geometry';
import {
  type BaseListEntityProps,
  hasSearchContentHits,
  type LayoutProps,
  useCharacterCount,
  useListLayout,
} from './list-entity/shared';
import { WideLayout } from './list-entity/wide-layout';

export {
  type EmailRowStyle,
  ListLayoutProvider,
  type NarrowLayoutVariant,
} from './list-entity/shared';

interface ListEntityProps extends BaseListEntityProps {
  showUnrollNotifications?: boolean;
  /** Collection-owned schedule metadata for the original entity row. */
  scheduleStatus?: JSX.Element;
  /** Stored reference properties to show beside the row's other properties. */
  referencePropertyIds?: readonly string[];
}

export function MaybeEntityRow(props: {
  entityId: string;
  children: JSX.Element;
  config?: EntityRowConfig;
  /** The swipe surface's opaque fill, when the row has one of its own. */
  rowBgClass?: string;
}) {
  const ctx = useContext(SwipableRowContext);
  return (
    <Show when={isTouchDevice() && ctx} fallback={props.children}>
      <SwipableRow
        id={props.entityId}
        swipeLeftColor={props.config?.swipeLeftColor}
        swipeLeftRevealedComponent={props.config?.swipeLeftRevealedComponent}
        swipeRightColor={props.config?.swipeRightColor}
        swipeRightRevealedComponent={props.config?.swipeRightRevealedComponent}
        rowBgClass={props.rowBgClass}
      >
        {props.children}
      </SwipableRow>
    </Show>
  );
}

export function ListEntity(props: ListEntityProps) {
  // Legacy Soup callers do not pass row behavior explicitly yet.
  const soupView = useMaybeSoupView();
  const rowActions = children(() => props.actions);
  const touchActions = children(() => props.touchActions);
  const leadingAction = children(() => props.leadingAction);
  const titleLeading = children(() => props.titleLeading);
  const icon = children(() => props.icon);
  const titleTrailing = children(() => props.titleTrailing);
  const meta = children(() => props.meta);
  const metaEnd = children(() => props.metaEnd);
  const previewLeading = children(() => props.previewLeading);
  const scheduleStatus = children(() => props.scheduleStatus);

  const unread = () => unreadFilterFn(props.entity);
  const classic = () =>
    props.rowStyle === 'classic' && isEmailEntity(props.entity);
  const isShared = useIsShared(props.entity);

  createEffect(() => {
    if (!isWakeableDocument(props.entity)) return;

    enqueueDocumentWakeup(props.entity);
  });

  subscribeToStreamState(props.entity.id, props.entity.type);
  const streamState = getStreamState(props.entity.id);

  const hasNotifications = () => {
    if (!props.showUnrollNotifications) return false;
    if (!isWithNotification(props.entity)) return false;
    return (
      filterNotDoneNotifications(
        filterValidNotifications(props.entity.notifications?.())
      ).length > 0
    );
  };

  const [snippetContainerRef, setSnippetContainerRef] = createSignal<
    HTMLElement | undefined
  >();
  const chars = useCharacterCount(() =>
    props.deferInteractions && !hasSearchContentHits(props.entity)
      ? undefined
      : snippetContainerRef()
  );

  // For singleton hits on a SnippetEntity, expanding "show more" only adds
  // value when windowSearchMatch trimmed text — otherwise the inline
  // snippet already shows everything.
  const isContentHitsRedundant = () => {
    if (!isHitSnippetEntity(props.entity)) return false;
    if (!isSearchEntity(props.entity)) return false;
    const hits = props.entity.search.contentHitData;
    if (!hits || hits.length !== 1) return false;
    return isHitSnippetComplete(hits[0].content, chars());
  };

  // Render the highlighted hit snippet whenever the entity has hits — even
  // if the expandable panel is suppressed as redundant, the inline snippet
  // should still highlight the match.
  const showHitSnippet = () =>
    !props.hideContentHits && hasSearchContentHits(props.entity);

  const showContentHits = () => showHitSnippet() && !isContentHitsRedundant();

  // Forward fields independently. A dynamic object spread would make a
  // selection change reevaluate every layout input and its downstream memos.
  const layoutProps: LayoutProps = {
    get timestamp() {
      return props.timestamp;
    },
    get entity() {
      return props.entity;
    },
    get actions() {
      return !isTouchDevice() ? rowActions() : undefined;
    },
    get leadingAction() {
      return isTouchDevice() ? touchActions() : leadingAction();
    },
    get titleLeading() {
      return titleLeading();
    },
    get icon() {
      return icon();
    },
    get titleTrailing() {
      return titleTrailing();
    },
    get meta() {
      return meta();
    },
    get metaEnd() {
      return metaEnd();
    },
    get previewLeading() {
      return previewLeading();
    },
    get scheduleStatus() {
      return scheduleStatus();
    },
    get referenceProperties() {
      return referenceProperties();
    },
    get authorDisplayName() {
      return props.authorDisplayName;
    },
    get checked() {
      return props.checked;
    },
    get hideCheckbox() {
      return props.hideCheckbox;
    },
    get onChecked() {
      return props.onChecked;
    },
    get unread() {
      return unread();
    },
    get classic() {
      return classic();
    },
    get isShared() {
      return isShared();
    },
    get hasNotifications() {
      return hasNotifications();
    },
    get showHitSnippet() {
      return showHitSnippet();
    },
    get streamState() {
      return streamState();
    },
    setSnippetContainerRef,
    get chars() {
      return chars();
    },
    get onProjectClick() {
      return props.onProjectClick;
    },
    get onFilterByTag() {
      return props.onFilterByTag ?? soupView?.filterByTag;
    },
    get labels() {
      return props.labels;
    },
    get showCalendarAttendance() {
      return (
        props.showCalendarAttendance ??
        (soupView?.activeTab() ?? 'all') === 'all'
      );
    },
  };

  const draggable = createEntityDraggable({
    entity: props.entity,
    splitId: useSplitPanel()?.handle?.id,
    deferUntilInteraction: () => props.deferInteractions === true,
  });

  const listLayout = useListLayout();
  const isWide = listLayout?.isWide ?? (() => true);
  const referenceProperties = children(() => (
    <Show when={props.referencePropertyIds}>
      {(ids) => (
        <EntityReferenceProperties
          entity={props.entity}
          propertyIds={ids()}
          compact={!isWide()}
        />
      )}
    </Show>
  ));
  const isCondensedVariant = () => listLayout?.narrowLayout() === 'condensed';
  const usesCondensedNarrowLayout = () => !isWide() && isCondensedVariant();
  const isSingleLineVariant = () =>
    listLayout?.narrowLayout() === 'single-line';
  // Compact email rows span the list edge to edge like a mail client's, so the
  // highlight is a full-bleed band and the open row's accent bar runs its
  // whole height.
  const isNarrowEmail = () =>
    usesCompactEmailRow({
      wide: isWide(),
      touch: isTouchDevice(),
      narrowLayout: listLayout?.narrowLayout(),
      email: isEmailEntity(props.entity),
    });

  // A touch row's swipe surface is opaque so the swipe actions stay hidden
  // under it, which covers the row's own fill; a Classic row paints the
  // surface with its fill instead. The selection tint is translucent, so it
  // goes over the panel color rather than replacing it.
  const swipeFill = () => {
    if (!classic()) return undefined;
    // The selected fill is an image over the panel; pressing keeps it under
    // the press grey (index.css).
    if (props.checked)
      return 'bg-panel bg-linear-to-b from-list-selected to-list-selected [--press-underlay:linear-gradient(var(--color-list-selected),var(--color-list-selected))]';
    return unread() ? 'bg-control' : undefined;
  };

  // Classic rows run wall to wall too, square, with a line between rows.
  const fullBleed = () => isNarrowEmail() || classic();

  const mobileStacks = createMemo(() => {
    if (!isTouchDevice()) return [];
    if (!props.showUnrollNotifications) return [];
    const notifs = props.entity.notifications?.();
    if (!notifs?.length) return [];
    const validNotifs = filterNotDoneNotifications(
      filterValidNotifications(notifs)
    );
    if (!validNotifs.length) return [];
    return stackNotifications(validNotifs);
  });

  return (
    <Entity.Root
      role={props.role}
      tabIndex={props.tabIndex}
      onKeyDown={props.onKeyDown}
      entity={props.entity}
      onClick={(e) => {
        if (e.metaKey && props.onChecked) {
          props.onChecked(!props.checked, e.shiftKey);
          return;
        }
        props.onClick?.(e);
      }}
      ref={mergeRefs(props.ref, draggable)}
      data-press-surface
      class={cn(
        // The row family class carries the --soup-row-* geometry (ListEntity.css)
        // that the layouts below and the soup group headers both read, so it has
        // to track which layout the Switch actually renders.
        isWide() ? SOUP_ROW_CLASS.wide : SOUP_ROW_CLASS.narrow,
        'soup-list-entity @container/entity relative group/narrow flex flex-col py-0.5',
        fullBleed()
          ? // The gutter moves inside, so text still lines up with the headers.
            'w-full px-(--soup-row-gutter)'
          : 'rounded-xl w-[calc(100%-0.5rem)] mr-1',
        // Keep avatar-group separators in sync with the row background so they
        // blend into it instead of creating visible rings.
        '[--avatar-group-separator:var(--color-panel)]',
        // Every Classic row ends in the same faint line, wall to wall, so
        // each pair of rows shares exactly one, read or unread. It sits on
        // the row's own last pixel, which the stacked layouts reserve with
        // their (hidden) `InboxDivider`.
        classic() &&
          'after:pointer-events-none after:absolute after:inset-x-0 after:bottom-0 after:h-px after:bg-edge-divider',
        // Unread rows are lifted onto the control surface of the sidebar's
        // Accounts section, with no edge of their own beside the shared line.
        // State fills below (selected, highlighted, hover) still win over it.
        classic() &&
          unread() &&
          'bg-control [--avatar-group-separator:var(--color-control)]',
        {
          'min-h-10': !isMobile() && !usesCondensedNarrowLayout(),
          'min-h-9': !isMobile() && usesCondensedNarrowLayout(),
          'touch:min-h-[44px]': isEmailEntity(props.entity),
          'mx-(--soup-row-gutter)': !isMobile() && !fullBleed(),
          'bg-list-selected [--avatar-group-separator:var(--color-list-selected)]':
            props.checked,
          'bg-list-selected-highlighted [--avatar-group-separator:var(--color-list-selected-highlighted)]':
            props.checked && props.highlighted,
          'bg-list-highlighted [--avatar-group-separator:var(--color-list-highlighted)]':
            props.highlighted && !props.checked && !isTouchDevice(),
          'hover:bg-list-hover hover:[--avatar-group-separator:var(--color-list-hover)]':
            !props.highlighted && !props.checked && !isTouchDevice(),
          'focus-within:bg-list-hover focus-within:[--avatar-group-separator:var(--color-list-hover)]':
            !!rowActions() && !props.highlighted && !props.checked,
          'before:absolute before:left-0 before:w-0.5 before:bg-accent':
            props.current,
          'before:inset-y-2 before:rounded-full': props.current && !fullBleed(),
          'before:inset-y-0': props.current && fullBleed(),
        }
      )}
      aria-current={props.current ? 'true' : undefined}
      onMouseMove={props.onMouseMove}
    >
      <Switch>
        <Match when={isWide()}>
          <MaybeEntityRow
            entityId={props.entity.id}
            config={props.entityRowConfig}
            rowBgClass={swipeFill()}
          >
            <WideLayout {...layoutProps} />
          </MaybeEntityRow>
        </Match>
        {/* Mixed-type lists (Search) render every entity as one line, ahead
            of the taller per-type mobile layouts below. */}
        <Match when={isSingleLineVariant()}>
          <MaybeEntityRow
            entityId={props.entity.id}
            config={props.entityRowConfig}
          >
            <NarrowSingleLineLayout {...layoutProps} />
          </MaybeEntityRow>
        </Match>
        {/* Email lists on desktop stack their rows compactly; mixed lists keep
            the per-type icon that tells their rows apart. */}
        <Match
          when={isNarrowEmail() && isEmailEntity(props.entity) && props.entity}
        >
          {(entity) => (
            <MaybeEntityRow
              entityId={props.entity.id}
              config={props.entityRowConfig}
            >
              <NarrowEmailLayout {...layoutProps} entity={entity()} />
            </MaybeEntityRow>
          )}
        </Match>
        <Match when={isTouchDevice() && mobileStacks().length > 0}>
          <Entity.Notification.MobileStackRows
            stacks={mobileStacks()}
            scheduleStatus={scheduleStatus()}
            entity={props.entity}
            entityRowConfig={props.entityRowConfig}
          />
        </Match>
        <Match
          when={
            isTouchDevice() &&
            ((isChannelEntity(props.entity) && !isCondensedVariant()) ||
              props.showUnrollNotifications ||
              isEmailEntity(props.entity))
          }
        >
          <MaybeEntityRow
            entityId={props.entity.id}
            config={props.entityRowConfig}
            rowBgClass={swipeFill()}
          >
            <NarrowInboxLayout {...layoutProps} />
          </MaybeEntityRow>
        </Match>
        <Match when={!isMobile() && usesCondensedNarrowLayout()}>
          <MaybeEntityRow
            entityId={props.entity.id}
            config={props.entityRowConfig}
          >
            <NarrowCondensedLayout {...layoutProps} />
          </MaybeEntityRow>
        </Match>
        <Match when={true}>
          <MaybeEntityRow
            entityId={props.entity.id}
            config={props.entityRowConfig}
          >
            <NarrowLayout {...layoutProps} />
          </MaybeEntityRow>
        </Match>
      </Switch>

      <Show when={hasNotifications() && !isTouchDevice()}>
        <div class="px-2 pb-1.5 -mt-1 min-w-0 overflow-hidden">
          <div class={cn('min-w-0 flex-1 ml-2 @lg/entity:ml-6')}>
            <Show when={isWithNotification(props.entity) && !showContentHits()}>
              <Entity.Notification.Stacks
                entity={props.entity}
                visibleCount={3}
              />
            </Show>
          </div>
        </div>
      </Show>

      <Show when={showContentHits()}>
        <div class="flex gap-2 size-full items-center text-sm px-2 pb-1 -mt-2 min-w-0">
          <div
            class={cn('min-w-0 flex-1 overflow-hidden ml-4 @lg/entity:ml-6')}
          >
            <Entity.Search.ContentHits
              entity={props.entity}
              onClick={props.onContentHitClick}
              visibleCount={0}
            />
          </div>
        </div>
      </Show>

      {/* A Classic row that opens its group (or the list) also gets the line
          above it, so every row has one on each edge. Rows within a group
          share the previous row's line instead, so none is doubled. Like
          the bottom line, it sits in the row's own top padding, outside a
          touch row's opaque swipe surface. */}
      <Show when={classic() && props.isFirstInGroup}>
        <div
          aria-hidden="true"
          data-row-top-line
          class="pointer-events-none absolute inset-x-0 top-0 h-px bg-edge-divider"
        />
      </Show>
    </Entity.Root>
  );
}
