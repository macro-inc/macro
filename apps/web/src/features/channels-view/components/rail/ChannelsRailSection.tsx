import {
  ViewSidebar,
  CollapsibleSection as WorkspaceSection,
} from '@app/components/view-shell';
import { ScrollArea } from '@core/component/ScrollArea';
import { createScrollTopFade } from '@core/util/createScrollTopFade';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CaretUpIcon from '@icon/system/regular/caret-up.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Button, cn, Tooltip } from '@ui';
import { CollapseTransition } from '@ui/components/CollapseTransition';
import { Skeleton } from '@ui/components/Skeleton';
import {
  createContext,
  createSignal,
  For,
  type JSX,
  Match,
  Show,
  Suspense,
  Switch,
  useContext,
} from 'solid-js';
import { useOffscreenActivity } from './hooks/useOffscreenActivity';

/** Height a collapsed section keeps: its header row, in px. */
export const COLLAPSED_SECTION_HEIGHT = 32;
const SectionContainerContext = createContext<() => HTMLElement | undefined>();

function SectionScrollArea(props: {
  contentRef: (element: HTMLDivElement) => void;
  containerClass?: string;
  class?: string;
  activityTargetId?: string;
  activityLabel?: string;
  activityTooltip?: boolean;
  children: JSX.Element;
}) {
  const [scrollRoot, setScrollRoot] = createSignal<HTMLDivElement>();
  createScrollTopFade(scrollRoot);
  const activity = useOffscreenActivity({
    scrollRoot,
    targetId: () => props.activityTargetId,
  });

  return (
    <div class={cn('relative min-h-0 flex-1', props.containerClass)}>
      <ScrollArea.Root class="h-full w-full">
        <ScrollArea.Viewport
          ref={(element) => {
            setScrollRoot(element);
            props.contentRef(element);
          }}
          class="h-full flex-auto"
        >
          <div>
            <div role="group" class={props.class}>
              <Suspense
                fallback={
                  <RailListSkeleton
                    variant="channel"
                    label="Loading conversations"
                    count={4}
                  />
                }
              >
                {props.children}
              </Suspense>
            </div>
          </div>
        </ScrollArea.Viewport>
        <ScrollArea.Scrollbar />
      </ScrollArea.Root>
      <Show when={activity.direction()}>
        {(direction) => (
          <Tooltip
            label={props.activityLabel ?? 'New activity'}
            placement={direction() === 'start' ? 'bottom' : 'top'}
            disabled={!props.activityTooltip}
            class={cn(
              'absolute left-1/2 z-annotation-layer max-w-[calc(100%-0.5rem)] -translate-x-1/2',
              direction() === 'start' ? 'top-1' : 'bottom-1'
            )}
          >
            <button
              type="button"
              class="flex h-7 max-w-full items-center gap-1 rounded-full border border-edge bg-surface px-2 text-xxs font-medium text-ink-muted shadow-sm transition-colors hover:text-ink focus-visible:ring-2 focus-visible:ring-accent"
              aria-label={`${props.activityLabel ?? 'New activity'} ${
                direction() === 'start' ? 'above' : 'below'
              }; scroll to it`}
              onClick={activity.scrollToTarget}
            >
              <Switch>
                <Match when={direction() === 'start'}>
                  <CaretUpIcon class="size-3 shrink-0" />
                </Match>
                <Match when={true}>
                  <CaretDownIcon class="size-3 shrink-0" />
                </Match>
              </Switch>
              <Show when={props.activityLabel}>
                {(label) => <span class="truncate">{label()}</span>}
              </Show>
            </button>
          </Tooltip>
        )}
      </Show>
    </div>
  );
}

/**
 * How an open section claims height in its flex column.
 *
 * - `share`: natural height, shrinkable, capped by `maxHeight` — the even
 *   split of the column its caller computes from how many siblings are open.
 *   Without a cap one long list squeezes its siblings down to nothing.
 * - `fill`: grows into whatever the column has left. Give it to the
 *   bottom-most open section only, so no slack is left under the list.
 * - `content`: natural height, never shrunk below it, capped at a third of
 *   the column so a long list still leaves room for its siblings.
 */
type CollapsibleSectionSizing = 'share' | 'fill' | 'content';

function CollapsibleSectionRoot(props: {
  open: boolean;
  sizing?: CollapsibleSectionSizing;
  /** CSS length capping a `share` section, e.g. `calc(100% / 3)`. */
  maxHeight?: string;
  class?: string;
  children: JSX.Element;
}) {
  let sectionRef: HTMLElement | undefined;
  const sizing = () => props.sizing ?? 'share';

  return (
    <SectionContainerContext.Provider value={() => sectionRef}>
      <section
        ref={sectionRef}
        class={cn(
          'group/sidebar-section flex min-h-0 flex-col gap-(--sidebar-section-content-gap)',
          !props.open && 'shrink-0',
          props.open && sizing() === 'fill' && 'flex-1',
          props.open && sizing() === 'share' && 'shrink',
          props.open && sizing() === 'content' && 'shrink-0 max-h-1/3',
          props.class
        )}
        style={
          props.open && sizing() === 'share' && props.maxHeight
            ? { 'max-height': props.maxHeight }
            : undefined
        }
      >
        {props.children}
      </section>
    </SectionContainerContext.Provider>
  );
}

function CollapsibleSectionHeader(props: {
  focused: boolean;
  focusWithin: boolean;
  class?: string;
  ref?: (element: HTMLElement) => void;
  children: JSX.Element;
}) {
  return (
    <WorkspaceSection.Header
      ref={props.ref}
      class={cn(
        'w-full rounded-lg text-xs leading-5 font-medium text-ink-muted transition-colors group-hover/sidebar-section:text-ink',
        props.focused && 'bg-hover text-ink-muted',
        !props.focused && props.focusWithin && 'text-ink-muted',
        props.class
      )}
    >
      {props.children}
    </WorkspaceSection.Header>
  );
}

function CollapsibleSectionContent(props: {
  open: boolean;
  contentRef: (element: HTMLDivElement) => void;
  containerClass?: string;
  class?: string;
  activityTargetId?: string;
  activityLabel?: string;
  activityTooltip?: boolean;
  children: JSX.Element;
}) {
  const container = useContext(SectionContainerContext);

  return (
    <CollapseTransition
      open={props.open}
      container={container}
      collapsedSize={COLLAPSED_SECTION_HEIGHT}
    >
      <SectionScrollArea
        contentRef={props.contentRef}
        containerClass={props.containerClass}
        class={props.class}
        activityTargetId={props.activityTargetId}
        activityLabel={props.activityLabel}
        activityTooltip={props.activityTooltip}
      >
        {props.children}
      </SectionScrollArea>
    </CollapseTransition>
  );
}

export const CollapsibleSection = {
  Root: CollapsibleSectionRoot,
  Header: CollapsibleSectionHeader,
  Content: CollapsibleSectionContent,
};

/**
 * Rail rows while a list loads or pages: avatar and name for a channel row,
 * a two-line card for a recent conversation.
 */
export function RailListSkeleton(props: {
  variant: 'channel' | 'recent';
  label?: string;
  count?: number;
}) {
  const rows = () =>
    Array.from({ length: props.count ?? 3 }, (_, index) => index);
  return (
    <Skeleton.Root label={props.label ?? 'Loading more conversations'}>
      <For each={rows()}>
        {(row) => (
          <div
            class={cn(
              'flex items-center',
              props.variant === 'channel' &&
                'h-(--sidebar-row-height) gap-(--sidebar-label-gap) px-(--sidebar-item-inset) touch:h-11',
              props.variant === 'recent' && 'h-20 items-start gap-3 px-2 py-2'
            )}
          >
            <Skeleton.Circle size={props.variant === 'channel' ? 5 : 8} />
            <div class="flex min-w-0 flex-1 flex-col">
              <Skeleton.Line width={row % 2 === 0 ? '1/2' : '2/3'} />
              <Show when={props.variant === 'recent'}>
                <Skeleton.Line size="xs" width="4/5" />
              </Show>
            </div>
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}

export function RailListError(props: {
  retry: () => Promise<void>;
  compact?: boolean;
}) {
  return (
    <div
      class={cn(
        'flex items-center justify-center gap-2 px-2 text-xs text-ink-muted',
        props.compact ? 'py-2' : 'min-h-20 flex-col'
      )}
    >
      <span>Couldn’t load conversations.</span>
      <Button
        variant="secondary"
        size="xs"
        onClick={() => fireAndForget(props.retry(), 'channels-view')}
      >
        Try again
      </Button>
    </div>
  );
}

export function CreateRailAction(props: {
  label: string;
  onClick: () => void;
}) {
  return (
    <ViewSidebar.Control aria-label={props.label} onClick={props.onClick}>
      <PlusIcon class="size-3.5" />
    </ViewSidebar.Control>
  );
}
