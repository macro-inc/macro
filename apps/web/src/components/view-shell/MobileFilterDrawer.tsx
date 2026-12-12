import type { SearchableOptionSourceFactory } from '@app/features/next-soup/soup-view/filters-bar/option-source';
import { SearchableSourceStatus } from '@app/features/next-soup/soup-view/filters-bar/searchable-multi-select';
import { t } from '@app/lib/i18n';
import { useInfiniteScrollSentinel } from '@app/lib/primitives/infinite-scroll-sentinel';
import {
  MobileDrawer,
  scrollToFocusedInput,
} from '@components/app/mobile/MobileDrawer';
import { ScrollIndicators } from '@core/component/VerticalScrollIndicators';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import FilterIcon from '@icon/system/regular/funnel-simple.svg';
import SlidersHorizontalIcon from '@icon/system/regular/sliders-horizontal.svg?component-solid';
import XIcon from '@icon/system/regular/x.svg';
import { Accordion, useAccordionContext } from '@kobalte/core/accordion';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button, CountBadge, cn, inputClasses } from '@ui';
import {
  type Accessor,
  children,
  createContext,
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  Show,
  useContext,
} from 'solid-js';

const ScrollContext = createContext<Accessor<HTMLElement | undefined>>();

type MobileFilterDrawerProps = {
  children: JSX.Element;
  activeCount: number;
  /** Semantic filtering can be active even when the visible count is zero. */
  hasActiveFilters?: boolean;
  onClear: () => void;
  clearLabel?: string;
  triggerLabel?: string;
  /**
   * `filter` when the drawer holds only filters and a Display button beside
   * it has the view's other controls, which then owns the sliders glyph.
   */
  triggerIcon?: 'controls' | 'filter';
  label?: string;
  class?: string;
  /**
   * The trigger sits in an in-flow header row, sized and framed like the
   * row's other icon buttons, rather than floating as an island.
   */
  inline?: boolean;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  onContentPresentChange?: (present: boolean) => void;
  /** Overlays the bottom of the scroll content, immediately above the footer. */
  contentOverlay?: () => JSX.Element;
  /** Additional controls beside Clear all, also shown without active filters. */
  footer?: JSX.Element;
  /** Trailing actions rendered within the drawer's dialog scope. */
  footerEnd?: () => JSX.Element;
};

/** Presentation only; callers own filter state and compose the drawer contents. */
function Root(props: MobileFilterDrawerProps) {
  const [scrollRef, setScrollRef] = createSignal<HTMLElement>();
  const [overlayRef, setOverlayRef] = createSignal<HTMLDivElement>();
  const overlaySize = createElementSize(overlayRef);
  const [trigger, setTrigger] = createSignal<HTMLButtonElement>();

  return (
    <MobileDrawer
      side="bottom"
      open={props.open}
      onOpenChange={props.onOpenChange}
      onContentPresentChange={props.onContentPresentChange}
      preventScroll={false}
      preventScrollbarShift={false}
      breakPoints={[0.85]}
      restoreFocus
      finalFocusEl={trigger()}
    >
      <MobileDrawer.Trigger
        ref={setTrigger}
        as={Button}
        aria-label={props.triggerLabel ?? t('viewMenus.openFilters')}
        variant={props.inline ? 'secondary' : 'ghost'}
        finish={props.inline ? undefined : 'island'}
        size={props.activeCount > 0 ? 'md' : 'icon-md'}
        class={cn('pointer-events-auto relative z-10 shrink-0', props.class)}
      >
        <Show
          when={props.triggerIcon === 'filter'}
          fallback={<SlidersHorizontalIcon class="size-6 shrink-0" />}
        >
          <FilterIcon class="size-6 shrink-0" />
        </Show>
        <CountBadge count={props.activeCount} />
      </MobileDrawer.Trigger>
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          aria-label={props.label ?? t('viewMenus.filters')}
          class="h-[80vh]"
        >
          <MobileDrawer.Handle class="pb-1" />
          <div class="flex shrink-0 items-center justify-between gap-3 px-6 pb-3">
            <h2 class="truncate text-lg font-semibold text-ink">
              {props.label ?? t('viewMenus.filters')}
            </h2>
            <MobileDrawer.Close
              as={Button}
              variant="ghost"
              size="icon-sm"
              aria-label={t('viewMenus.closeFilters')}
              class="shrink-0 rounded-full bg-ink/6"
            >
              <XIcon class="size-4" />
            </MobileDrawer.Close>
          </div>
          <div class="relative min-h-0 flex-1">
            <ScrollIndicators scrollRef={scrollRef} noBorderStart noBorderEnd />
            <div
              ref={setScrollRef}
              onFocusIn={(e) => scrollToFocusedInput(e)}
              class="h-full overflow-y-auto scrollbar-hidden"
              style={{
                'padding-bottom': `calc(${overlaySize.height ?? 0}px + 0.75rem)`,
                'scroll-padding-bottom': `${overlaySize.height ?? 0}px`,
              }}
            >
              <ScrollContext.Provider value={scrollRef}>
                {props.children}
              </ScrollContext.Provider>
            </div>
            <div
              ref={setOverlayRef}
              class="absolute inset-x-0 bottom-0 z-10 bg-menu"
            >
              {props.contentOverlay?.()}
            </div>
          </div>
          <Footer
            activeCount={props.activeCount}
            hasActiveFilters={props.hasActiveFilters}
            onClear={props.onClear}
            clearLabel={props.clearLabel}
            footer={props.footer}
            footerEnd={props.footerEnd}
          />
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}

function Footer(
  props: Pick<
    MobileFilterDrawerProps,
    | 'activeCount'
    | 'hasActiveFilters'
    | 'onClear'
    | 'clearLabel'
    | 'footer'
    | 'footerEnd'
  >
) {
  const active = () => props.hasActiveFilters ?? props.activeCount > 0;
  const footer = children(() => props.footer);
  const end = children(() => props.footerEnd?.());
  return (
    <Show
      when={active() || footer.toArray().length > 0 || end.toArray().length > 0}
    >
      <div class="shrink-0 px-6 pt-3 pb-2">
        <div class="flex flex-wrap items-center gap-2">
          {footer()}
          <Show when={active()}>
            <Button
              variant="ghost"
              size="sm"
              class="min-h-10 px-4 text-failure-ink not-touch:not-disabled:hover:text-failure-ink"
              onClick={() => props.onClear()}
            >
              {props.clearLabel ?? t('viewMenus.clearAll')}
            </Button>
          </Show>
          <div class="ml-auto flex flex-wrap items-center justify-end gap-2">
            {end()}
          </div>
        </div>
      </div>
    </Show>
  );
}
function Section(props: {
  value: string;
  label: string;
  activeCount: number;
  class?: string;
  children: JSX.Element;
}) {
  const scrollRef = useContext(ScrollContext);
  const scrollToSection = (e: MouseEvent) => {
    const scrollEl = scrollRef?.();
    const item = (e.currentTarget as HTMLElement).closest(
      '[data-closed],[data-expanded]'
    );
    if (!scrollEl || !(item instanceof HTMLElement)) return;
    requestAnimationFrame(() => {
      if (!item.hasAttribute('data-expanded')) return;
      scrollEl.scrollTo({
        top:
          scrollEl.scrollTop +
          item.getBoundingClientRect().top -
          scrollEl.getBoundingClientRect().top,
        behavior: 'smooth',
      });
    });
  };

  return (
    <MobileDrawer.Section
      as={Accordion.Item}
      value={props.value}
      class={props.class}
    >
      <Accordion.Header>
        <Accordion.Trigger
          as={MobileDrawer.Item}
          class="group justify-between font-medium data-expanded:bg-ink/5"
          onClick={scrollToSection}
        >
          <span class="font-medium">{props.label}</span>
          <div class="flex items-center gap-2">
            <CountBadge
              count={props.activeCount}
              class="group-data-expanded:hidden"
            />
            <CaretDownIcon class="size-4 text-ink-muted transition-transform duration-200 group-data-expanded:rotate-180" />
          </div>
        </Accordion.Trigger>
      </Accordion.Header>
      <Accordion.Content class="pt-1">{props.children}</Accordion.Content>
    </MobileDrawer.Section>
  );
}

function Option(props: {
  children: JSX.Element;
  icon?: JSX.Element;
  /** A separate action beside the checkbox, within its selection surface. */
  action?: JSX.Element;
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
  selectionMode?: 'single' | 'multiple';
  class?: string;
}) {
  const action = children(() => props.action);
  const item = () => (
    <MobileDrawer.Item
      role={props.selectionMode === 'single' ? 'radio' : 'checkbox'}
      aria-checked={props.checked}
      // Neighbouring checked boxes join through their own attribute: a sibling
      // rule keyed on `role` restyles every element with a role inserted
      // anywhere, such as each row a scrolling database grid mounts.
      data-checked-checkbox={
        props.selectionMode !== 'single' && props.checked && !action()
          ? ''
          : undefined
      }
      disabled={props.disabled}
      class={cn(
        '[&[data-checked-checkbox]:has(+[data-checked-checkbox])]:rounded-b-none [&[data-checked-checkbox]+[data-checked-checkbox]]:rounded-t-none',
        action() ? 'min-w-0 flex-1 aria-checked:bg-transparent' : props.class
      )}
      onClick={() => props.onChange(!props.checked)}
    >
      <Show when={props.icon}>
        {(icon) => (
          <span
            aria-hidden="true"
            class="flex size-5 shrink-0 items-center justify-center text-ink-muted [&>svg]:size-5"
          >
            {icon()}
          </span>
        )}
      </Show>
      <span class="min-w-0 flex-1 truncate">{props.children}</span>
      <span class="flex size-5 shrink-0 items-center justify-center">
        <Show when={props.checked}>
          <CheckIcon class="size-4 text-ink" />
        </Show>
      </span>
    </MobileDrawer.Item>
  );
  return (
    <Show when={action()} fallback={item()}>
      {(action) => (
        <div
          data-checked-checkbox={
            props.selectionMode !== 'single' && props.checked ? '' : undefined
          }
          class={cn(
            'flex items-center gap-1 rounded-[20px] [&[data-checked-checkbox]:has(+[data-checked-checkbox])]:rounded-b-none [&[data-checked-checkbox]+[data-checked-checkbox]]:rounded-t-none',
            props.checked && 'bg-ink/8',
            props.class
          )}
        >
          {item()}
          {action()}
        </div>
      )}
    </Show>
  );
}

function SourceOptions<TId extends string>(props: {
  groupId: string;
  createSource: SearchableOptionSourceFactory<TId>;
  activeIds: Accessor<readonly TId[]>;
  enabled: Accessor<boolean>;
  placeholder?: string;
  onChange: (id: TId, checked: boolean) => void;
}) {
  const accordion = useAccordionContext();
  const source = props.createSource(
    props.activeIds,
    () =>
      props.enabled() &&
      accordion.listState().selectionManager().isSelected(props.groupId)
  );
  let input: HTMLInputElement | undefined;
  const committedWindow = createMemo(source.windowKey);
  createEffect(() => {
    if (committedWindow() !== undefined)
      input?.scrollIntoView({ block: 'nearest' });
  });
  const visible = createMemo(() => {
    const ids = new Set(source.visibleIds());
    return source.options().filter((option) => ids.has(option.id));
  });
  // Further pages load as the end of the options scrolls into view. The
  // sentinel opts out of scroll anchoring, which would otherwise hold it in
  // view as pages land above it.
  const [sentinel, setSentinel] = createSignal<HTMLDivElement>();
  useInfiniteScrollSentinel({
    sentinel,
    hasNextPage: () => source.hasNext() && !source.error(),
    isFetchingNextPage: source.loading,
    fetchNextPage: source.next,
  });
  return (
    <>
      <div class="px-3 py-2">
        <input
          ref={input}
          class={inputClasses({ class: 'w-full' })}
          value={source.search()}
          placeholder={props.placeholder}
          aria-label={props.placeholder}
          onInput={(event) => source.setSearch(event.currentTarget.value)}
        />
      </div>
      <SearchableSourceStatus source={source} />
      <For each={visible()}>
        {(option) => (
          <Option
            checked={props.activeIds().includes(option.id)}
            disabled={option.disabled}
            onChange={(checked) => props.onChange(option.id, checked)}
            icon={option.icon?.()}
          >
            {option.content?.() ?? option.label}
          </Option>
        )}
      </For>
      <Show
        when={source.error()}
        fallback={
          <Show when={source.hasNext()}>
            <div ref={setSentinel} class="h-px [overflow-anchor:none]" />
          </Show>
        }
      >
        <MobileDrawer.Item
          disabled={source.loading()}
          onClick={() => fireAndForget(source.retry(), 'filter-options')}
        >
          {t('viewMenus.retryOptions')}
        </MobileDrawer.Item>
      </Show>
    </>
  );
}

export const MobileFilterDrawer = Object.assign(Root, {
  Section,
  Option,
  SourceOptions,
});
