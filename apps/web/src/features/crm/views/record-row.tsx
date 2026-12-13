import { ArchivedRecordBadge } from '../components/record-archived-status';
import '@entity/composed/ListEntity.css';
import {
  SwipableRow,
  SwipableRowContext,
} from '@components/app/mobile/SwipableRow';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createEntityDraggable, Entity, unreadFilterFn } from '@entity';
import { NarrowLayout } from '@entity/composed/list-entity/narrow-layout';
import { SOUP_ROW_CLASS } from '@entity/composed/list-entity/row-geometry';
import {
  type BaseListEntityProps,
  type LayoutProps,
  useListLayout,
} from '@entity/composed/list-entity/shared';
import type { EntityRowConfig } from '@entity/extractors-notification';
import { mergeRefs } from '@solid-primitives/refs';
import { cn } from '@ui/utils/classname';
import {
  type Component,
  type JSX,
  Match,
  Show,
  Switch,
  useContext,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { useMaybeSoup } from '../../next-soup/soup-context';
import { useCrmContext } from '../context/crm-context';

function MaybeEntityRow(props: {
  entityId: string;
  children: JSX.Element;
  config?: EntityRowConfig;
}) {
  const ctx = useContext(SwipableRowContext);
  return (
    <Show when={isMobile() && ctx} fallback={props.children}>
      <SwipableRow
        id={props.entityId}
        swipeLeftColor={props.config?.swipeLeftColor}
        swipeLeftRevealedComponent={props.config?.swipeLeftRevealedComponent}
        swipeRightColor={props.config?.swipeRightColor}
        swipeRightRevealedComponent={props.config?.swipeRightRevealedComponent}
      >
        {props.children}
      </SwipableRow>
    </Show>
  );
}

/**
 * CRM list row: selection, drag, and swipe chrome around a record-specific
 * grid layout whose columns line up across rows, mirroring `TaskListEntity`.
 */
export function CrmListRow(
  props: BaseListEntityProps & {
    layout: Component<LayoutProps>;
    /** The narrow row's line under the name, which the wide layout's own
     * columns carry. */
    narrowDetail?: string;
  }
) {
  const unread = () => unreadFilterFn(props.entity);

  const layoutProps = (): LayoutProps => ({
    entity: props.entity,
    checked: props.checked,
    hideCheckbox: props.hideCheckbox,
    onChecked: props.onChecked,
    unread: unread(),
    isShared: false,
    hasNotifications: false,
    showHitSnippet: false,
    streamState: undefined,
    setSnippetContainerRef: () => {},
    chars: 0,
    get titleTrailing() {
      return (
        <Show when={'hidden' in props.entity && props.entity.hidden}>
          <ArchivedRecordBadge />
        </Show>
      );
    },
    onProjectClick: props.onProjectClick,
  });

  const draggable = createEntityDraggable({
    entity: props.entity,
    splitId: useCrmContext().createNavigation().splitId,
    deferUntilInteraction: () => props.deferInteractions === true,
  });

  const isWide = useListLayout()?.isWide ?? (() => true);
  const soup = useMaybeSoup();

  return (
    <Entity.Root
      role={props.role}
      tabIndex={props.tabIndex}
      onKeyDown={props.onKeyDown}
      entity={props.entity}
      onClick={(e) => {
        // On touch, a tap adds or removes the row once a selection has begun.
        const selecting = isTouchDevice() && (soup?.selection.count() ?? 0) > 0;
        if ((e.metaKey || e.ctrlKey || selecting) && props.onChecked) {
          props.onChecked(!props.checked, e.shiftKey);
          return;
        }
        props.onClick?.(e);
      }}
      ref={mergeRefs(props.ref, draggable)}
      data-press-surface
      class={cn(
        // Carries the --soup-row-* geometry (ListEntity.css) that the narrow
        // layout below reads for its leading edge.
        isWide() ? SOUP_ROW_CLASS.wide : SOUP_ROW_CLASS.narrow,
        'soup-list-entity @container/entity w-[calc(100%-0.5rem)] mr-1 relative group/narrow flex flex-col py-0.5 rounded-xl',
        {
          'min-h-10 mx-(--soup-row-gutter)': !isMobile(),
          'bg-list-selected': props.checked,
          'bg-list-selected-highlighted':
            props.checked && props.highlighted && !isTouchDevice(),
          'bg-list-highlighted':
            props.highlighted && !props.checked && !isTouchDevice(),
          'hover:bg-list-hover':
            !props.highlighted && !props.checked && !isTouchDevice(),
        }
      )}
      onMouseMove={props.onMouseMove}
    >
      <Switch>
        <Match when={isWide()}>
          <MaybeEntityRow
            entityId={props.entity.id}
            config={props.entityRowConfig}
          >
            <Dynamic component={props.layout} {...layoutProps()} />
          </MaybeEntityRow>
        </Match>
        <Match when={true}>
          <MaybeEntityRow
            entityId={props.entity.id}
            config={props.entityRowConfig}
          >
            <div class="flex w-full min-w-0 flex-col">
              <NarrowLayout {...layoutProps()} />
              <Show when={props.narrowDetail}>
                {(detail) => (
                  // The name's 1.25rem line sits centred in the narrow row's
                  // fixed 44px track, so this line starts at its bottom edge
                  // (22px + 0.625rem) at any text size. The left padding lines
                  // it up with the name past its icon.
                  <div class="ph-no-capture mt-[calc(0.625rem-22px)] truncate pr-2 pb-2.5 pl-[calc(var(--soup-row-padding-l)+var(--soup-row-indicator-width)+var(--soup-row-column-gap)+1.5rem)] text-xs text-ink-muted">
                    {detail()}
                  </div>
                )}
              </Show>
            </div>
          </MaybeEntityRow>
        </Match>
      </Switch>
    </Entity.Root>
  );
}
