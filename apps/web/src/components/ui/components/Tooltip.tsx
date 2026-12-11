import type { HotkeyToken } from '@core/hotkey/tokens';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { PolymorphicProps } from '@kobalte/core/polymorphic';
import {
  Tooltip as KobalteTooltip,
  type TooltipTriggerProps as KobalteTooltipTriggerProps,
} from '@kobalte/core/tooltip';
import { mergeRefs } from '@solid-primitives/refs';
import {
  type Accessor,
  type ComponentProps,
  createContext,
  createMemo,
  createSignal,
  For,
  onCleanup,
  onMount,
  type ParentProps,
  Show,
  splitProps,
  useContext,
  type ValidComponent,
} from 'solid-js';
import { tooltipsEnabled } from '../signals/signals';
import { cn } from '../utils/classname';
import { Hotkey } from './Hotkey';
import { Surface } from './Surface';

export type TooltipClassOptions = {
  class?: string;
};

/** Canonical classes for tooltip content and tooltip-like static hints. */
export function tooltipClasses(options: TooltipClassOptions = {}): string {
  return cn(
    'flex items-center justify-center rounded-lg bg-tooltip p-2 text-xs text-ink-muted wrap-break-word',
    options.class
  );
}

const TooltipContext = createContext<{
  visible: Accessor<boolean>;
  close: () => void;
  dismiss: () => void;
  /** The trigger was pressed: no tooltip until the pointer leaves it. */
  press: () => void;
  release: () => void;
}>();

type TooltipRootProps = ComponentProps<typeof KobalteTooltip> & {
  /** Only open while this element's text is out of sight: hidden, truncated, or past its line clamp. */
  measureTarget?: () => HTMLElement | undefined;
};

function hidesText(target: HTMLElement) {
  if (target.getClientRects().length === 0) return true;
  if (target.scrollWidth > target.clientWidth) return true;
  const clamp = getComputedStyle(target).getPropertyValue('-webkit-line-clamp');
  return (
    clamp !== '' &&
    clamp !== 'none' &&
    target.scrollHeight > target.clientHeight
  );
}

function TooltipRoot(props: TooltipRootProps) {
  const [local, rest] = splitProps(props, [
    'children',
    'disabled',
    'open',
    'defaultOpen',
    'onOpenChange',
    'measureTarget',
  ]);
  // Every change re-runs visible(): one that hid the tooltip without closing
  // it leaves open() true, and the next opening must measure again.
  const [open, setOpen] = createSignal(local.defaultOpen ?? false, {
    equals: false,
  });
  // Kobalte cannot close a tooltip its owner holds open (`open`), yet its layer
  // still takes every Escape, so a dialog around it never closes. Escape hides
  // it until the owner lets go or Kobalte opens it again, like any tooltip.
  const held = createMemo(() => local.open === true);
  const holds = createMemo((count: number) => (held() ? count + 1 : count), 0);
  const [dismissedHold, setDismissedHold] = createSignal<number>();
  const dismissed = () => held() && dismissedHold() === holds();
  const [mounted, setMounted] = createSignal(false);
  onMount(() => setMounted(true));
  // A press means the control is in use: its tooltip would only cover what
  // it opens, so it stays hidden until the pointer leaves, as on desktops.
  const [pressed, setPressed] = createSignal(false);
  const allowsOpen = () => {
    if (!local.measureTarget) return true;
    const target = local.measureTarget();
    return !!target && hidesText(target);
  };
  const enabled = () =>
    import.meta.env.MODE !== 'test' &&
    !local.disabled &&
    !isTouchDevice() &&
    tooltipsEnabled();
  // Open state first: whatever tracks visible() then always hears it open,
  // even after a `disabled` that reads layout cut the rest short.
  const visible = () =>
    (local.open ?? open()) &&
    enabled() &&
    !dismissed() &&
    !pressed() &&
    (!local.measureTarget || (mounted() && allowsOpen()));
  const changeOpen = (value: boolean) => {
    const next = value && enabled() && allowsOpen() && !pressed();
    if (next) setDismissedHold(undefined);
    setOpen(next);
    local.onOpenChange?.(next);
  };

  return (
    <TooltipContext.Provider
      value={{
        visible,
        close: () => changeOpen(false),
        dismiss: () => {
          setDismissedHold(holds());
          changeOpen(false);
        },
        press: () => {
          setPressed(true);
          changeOpen(false);
        },
        release: () => setPressed(false),
      }}
    >
      <KobalteTooltip
        placement="bottom"
        ignoreSafeArea
        overflowPadding={16}
        fitViewport
        hideWhenDetached
        openDelay={400}
        closeDelay={0}
        flip
        gutter={4}
        {...rest}
        open={visible()}
        onOpenChange={changeOpen}
        disabled={!enabled()}
      >
        {local.children}
      </KobalteTooltip>
    </TooltipContext.Provider>
  );
}

function TooltipTrigger<T extends ValidComponent = 'button'>(
  props: PolymorphicProps<T, KobalteTooltipTriggerProps<T>>
) {
  const context = useContext(TooltipContext);
  // A removed trigger retires its popup through Solid's lifecycle, not a
  // document-wide observer. Disposing the root also disposes its portal.
  onCleanup(() => context?.close());
  const watchPresses = (element: HTMLElement) => {
    const press = () => context?.press();
    const release = () => context?.release();
    element.addEventListener('pointerdown', press);
    element.addEventListener('pointerleave', release);
    onCleanup(() => {
      element.removeEventListener('pointerdown', press);
      element.removeEventListener('pointerleave', release);
    });
  };
  return (
    <KobalteTooltip.Trigger<T>
      {...props}
      ref={mergeRefs(props.ref as (el: HTMLElement) => void, watchPresses)}
    />
  );
}

function TooltipContent(props: ComponentProps<typeof KobalteTooltip.Content>) {
  const context = useContext(TooltipContext);
  const [local, rest] = splitProps(props, [
    'class',
    'children',
    'onEscapeKeyDown',
  ]);
  return (
    <Show when={context?.visible()}>
      {/* Kobalte wraps the content in a positioner of the same size, which
          would otherwise take clicks meant for the controls under it. */}
      <div class="contents [&>[data-popper-positioner]]:pointer-events-none">
        <KobalteTooltip.Content
          {...rest}
          onEscapeKeyDown={(event) => {
            local.onEscapeKeyDown?.(event);
            if (!event.defaultPrevented) context?.dismiss();
          }}
          class={cn(
            // Kobalte mutates inline pointer-events as its layer stack changes.
            'pointer-events-none! z-tool-tip max-w-[calc(100vw-32px)]',
            local.class
          )}
        >
          <Surface class={tooltipClasses()} depth={3}>
            {local.children}
          </Surface>
        </KobalteTooltip.Content>
      </div>
    </Show>
  );
}

/** Keep tooltips above a fullscreen surface instead of behind the browser's top layer. */
function TooltipPortal(props: ComponentProps<typeof KobalteTooltip.Portal>) {
  let marker!: HTMLSpanElement;
  const [mount, setMount] = createSignal<HTMLElement>();
  onMount(() => {
    const sync = () => {
      const element = document.fullscreenElement;
      setMount(
        element instanceof HTMLElement && element.contains(marker)
          ? element
          : undefined
      );
    };
    sync();
    document.addEventListener('fullscreenchange', sync);
    onCleanup(() => document.removeEventListener('fullscreenchange', sync));
  });
  return (
    <>
      <span hidden ref={marker} />
      <KobalteTooltip.Portal {...props} mount={props.mount ?? mount()} />
    </>
  );
}

/** One line of text that shows all of itself in a tooltip only while it is cut short. */
export function TruncatedText(props: {
  text: string;
  class?: string;
  placement?: TooltipRootProps['placement'];
}) {
  let text!: HTMLSpanElement;
  return (
    <TooltipRoot measureTarget={() => text} placement={props.placement}>
      <TooltipTrigger as="span" ref={text} class={cn('truncate', props.class)}>
        {props.text}
      </TooltipTrigger>
      <TooltipPortal>
        <TooltipContent>
          <span class="min-w-0 wrap-anywhere">{props.text}</span>
        </TooltipContent>
      </TooltipPortal>
    </TooltipRoot>
  );
}

/**
 * TruncatedText for cells repeated by the hundred (board cards, gantt rows):
 * a native title, set on hover only while the text is cut short, so no cell
 * pays for a tooltip root.
 */
export function TruncatedCellText(props: { text: string; class?: string }) {
  return (
    <span
      class={cn('truncate', props.class)}
      onPointerEnter={(event) => {
        const text = event.currentTarget;
        if (hidesText(text)) text.title = props.text;
        else text.removeAttribute('title');
      }}
    >
      {props.text}
    </span>
  );
}

type TooltipProps = ParentProps<{
  hotkey?: HotkeyToken | HotkeyToken[];
  /** Raw shortcuts for actions without a registered HotkeyToken. */
  shortcut?: string | string[];
  placement?: TooltipRootProps['placement'];
  as?: 'div' | 'span';
  class?: string;
  label: string;
  /** Allows a non-interactive target to receive keyboard focus. */
  tabIndex?: number;
  disabled?: boolean;
  open?: boolean;
  measureTarget?: TooltipRootProps['measureTarget'];
}>;

/** Assembled tooltip; use the compound parts to keep a control as the trigger. */
function TooltipComponent(props: TooltipProps) {
  if (import.meta.env.MODE === 'test') return <>{props.children}</>;

  const tokens = () => {
    const value = props.hotkey;
    return value == null ? [] : Array.isArray(value) ? value : [value];
  };
  const shortcuts = () => {
    const value = props.shortcut;
    return value == null ? [] : Array.isArray(value) ? value : [value];
  };

  return (
    <TooltipRoot
      disabled={props.disabled}
      open={props.open}
      placement={props.placement}
      measureTarget={props.measureTarget}
    >
      <TooltipTrigger
        class={cn('inline-flex items-center', props.class)}
        tabIndex={props.tabIndex}
        as={props.as ?? 'div'}
      >
        {props.children}
      </TooltipTrigger>
      <TooltipPortal>
        <TooltipContent>
          <div class="flex items-center gap-2">
            <div class="text-xs">{props.label}</div>
            <Show when={tokens().length > 0 || shortcuts().length > 0}>
              <div class="ml-auto flex items-center gap-1">
                <For each={tokens()}>
                  {(token, index) => (
                    <>
                      <Hotkey token={token} theme="subtle" />
                      <Show when={index() < tokens().length - 1}>
                        <span class="text-ink-extra-muted">then</span>
                      </Show>
                    </>
                  )}
                </For>
                <For each={shortcuts()}>
                  {(shortcut, index) => (
                    <>
                      <Hotkey shortcut={shortcut} theme="subtle" />
                      <Show when={index() < shortcuts().length - 1}>
                        <span class="text-ink-extra-muted">then</span>
                      </Show>
                    </>
                  )}
                </For>
              </div>
            </Show>
          </div>
        </TooltipContent>
      </TooltipPortal>
    </TooltipRoot>
  );
}

/**
 * Supplemental context on desktop hover or keyboard focus.
 * @do Use compound parts to keep interactive controls as the trigger.
 * @do Pass measureTarget, or use TruncatedText, to show a full label only while its text is hidden or truncated.
 * @dont Repeat text the trigger already shows: no label-only hint on a labelled control.
 * @dont Put essential information only in a tooltip; touch devices do not show it.
 */
export const Tooltip = Object.assign(TooltipComponent, {
  Root: TooltipRoot,
  Trigger: TooltipTrigger,
  Portal: TooltipPortal,
  Content: TooltipContent,
});
