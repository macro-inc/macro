import CaretLeftIcon from '@icon/system/regular/caret-left.svg';
import { Button, type ButtonProps, ComposerSurface, cn } from '@ui';
import { children, createContext, type JSX, Show, useContext } from 'solid-js';
import { settingsTarget } from './core/settings-target';

/** Detail pages inherit the mobile sheet's header and compact spacing. */
export const SettingsSheetContext = createContext(false);

export function SettingsPageLayout(props: {
  contentClass?: string;
  children: JSX.Element;
}) {
  const inSheet = useContext(SettingsSheetContext);
  return (
    <div
      data-settings-page
      data-drawer-scroll-body={inSheet ? true : undefined}
      class="@container/settings-page h-full min-h-0 overflow-y-auto [overflow-anchor:none] select-children bg-panel"
    >
      {/* On touch, the insets are inside the scroll content so the page can
          scroll under the floating chrome. */}
      <div
        class={cn(
          'mx-auto w-full max-w-[960px]',
          inSheet
            ? '@container px-3 pt-2 pb-[max(24px,var(--mobile-sheet-safe-padding))]'
            : '@container px-12 pt-8 pb-24 @max-[480px]/settings-page:px-4 touch:px-5 touch:pt-[calc(var(--mobile-content-inset-top,0px)+2rem)] touch:pb-[calc(var(--mobile-content-inset-bottom,0px)+3rem)]',
          props.contentClass
        )}
      >
        {props.children}
      </div>
    </div>
  );
}

/*
 * Shared building blocks for the settings panels. Every settings tab composes
 * these so the whole menu shares one rhythm: a centered content column,
 * clear section headings, and raised composer surfaces with subtle row dividers.
 *
 *   <SettingsPage title="Account" description="…">
 *     <SettingsSection title="Profile">
 *       <SettingsCard>
 *         <SettingsRow label="Email">…</SettingsRow>
 *         <SettingsRow label="Full name">…</SettingsRow>
 *       </SettingsCard>
 *     </SettingsSection>
 *   </SettingsPage>
 */

/**
 * Scrolling page shell: a centered, max-width column with a large title and an
 * optional one-line description, followed by the page's sections.
 */
export function SettingsPage(props: {
  title: string;
  /** Layout width and spacing for the page content. */
  contentClass?: string;
  /** Spacing between the heading and page sections. */
  bodyClass?: string;
  /** Inline subpages need their own heading beneath the mobile sheet chrome. */
  showTitleInSheet?: boolean;
  /** Optional one-line subtitle; accepts text or inline markup (e.g. a link). */
  description?: JSX.Element;
  /** Brand mark left of the title, for provider detail pages. */
  icon?: JSX.Element;
  /** Controls beside the title; wrap below the text when the pane narrows. */
  actions?: JSX.Element;
  /** Renders a back affordance above the title for drill-in subpages. */
  onBack?: () => void;
  backLabel?: string;
  backRef?: (element: HTMLButtonElement) => void;
  children: JSX.Element;
}) {
  const inSheet = useContext(SettingsSheetContext);
  return (
    <SettingsPageLayout contentClass={props.contentClass}>
      <Show when={props.onBack}>
        <button
          ref={(element) => props.backRef?.(element)}
          type="button"
          class="mb-5 -ml-1.5 inline-flex items-center gap-1.5 rounded-md px-1.5 py-1 text-sm text-ink-muted outline-none hover:bg-ink/4 hover:text-ink keyboard-focus:focus-visible:bg-ink/6"
          onClick={props.onBack}
        >
          <CaretLeftIcon class="size-4" />
          {props.backLabel ?? 'Back'}
        </button>
      </Show>
      <header class="flex flex-wrap items-start justify-between gap-4 @max-[480px]/settings-page:flex-col @max-[480px]/settings-page:gap-3">
        <div class="flex min-w-0 grow basis-64 flex-col gap-1.5 @max-[480px]/settings-page:basis-auto">
          <Show when={!inSheet || props.showTitleInSheet || props.onBack}>
            <div class="flex min-w-0 items-center gap-3">
              <Show when={props.icon}>
                <div class="flex size-9 shrink-0 items-center justify-center [&_svg]:size-7 [&_img]:size-7">
                  {props.icon}
                </div>
              </Show>
              <h1 class="min-w-0 text-[26px]/tight font-medium tracking-[-0.025em] text-ink">
                {props.title}
              </h1>
            </div>
          </Show>
          <Show when={props.description}>
            <p class="text-sm leading-relaxed text-ink/60">
              {props.description}
            </p>
          </Show>
        </div>
        <Show when={props.actions}>
          <div class="max-w-full shrink-0 pt-1">{props.actions}</div>
        </Show>
      </header>
      <SettingsSections class={cn(inSheet ? 'mt-3' : 'mt-6', props.bodyClass)}>
        {props.children}
      </SettingsSections>
    </SettingsPageLayout>
  );
}

/**
 * The vertical rhythm between sections. SettingsPage uses it for its body;
 * settings shown outside a page, such as in a dialog, wrap their sections in it
 * so they keep the same spacing.
 */
export function SettingsSections(props: {
  class?: string;
  children: JSX.Element;
}) {
  const inSheet = useContext(SettingsSheetContext);
  return (
    <div class={cn('flex flex-col', inSheet ? 'gap-6' : 'gap-8', props.class)}>
      {props.children}
    </div>
  );
}

/**
 * A titled group within a page. The heading/description are optional so a page
 * can also drop a bare card straight under the title.
 */
export function SettingsSection(props: {
  title?: JSX.Element;
  /**
   * The settings search target, when the title is translated or not a plain
   * string. Defaults to the title.
   */
  target?: string;
  description?: string;
  /** Collapsible sections keep their heading visible when the body is closed. */
  expanded?: boolean;
  /** Right-aligned controls beside the section heading. */
  actions?: JSX.Element;
  class?: string;
  children: JSX.Element;
}) {
  const actions = children(() => props.actions);
  return (
    <section
      data-settings-target={
        props.target
          ? settingsTarget(props.target)
          : typeof props.title === 'string'
            ? settingsTarget(props.title)
            : undefined
      }
      tabIndex={-1}
      class={cn('scroll-mt-4 outline-none', props.class)}
    >
      <Show when={props.title || actions()}>
        <div class="mb-2 flex flex-wrap items-start justify-between gap-3">
          <div class="flex min-w-0 flex-col gap-1">
            <Show when={props.title}>
              <h2 class="text-base font-medium text-ink">{props.title}</h2>
            </Show>
            <Show when={props.description}>
              <p class="text-sm leading-relaxed text-ink-muted">
                {props.description}
              </p>
            </Show>
          </div>
          <Show when={actions()}>
            <div class="shrink-0">{actions()}</div>
          </Show>
        </div>
      </Show>
      <Show when={props.expanded ?? true}>
        <SettingsSurface class="flex flex-col gap-2 p-4">
          {props.children}
        </SettingsSurface>
      </Show>
    </section>
  );
}

/** Nested groups share their section's surface instead of stacking shadows. */
const SettingsSurfaceContext = createContext(false);

export function SettingsSurface(props: {
  class?: string;
  children: JSX.Element;
}) {
  const nested = useContext(SettingsSurfaceContext);
  return (
    <Show
      when={!nested}
      fallback={<div class={props.class}>{props.children}</div>}
    >
      <ComposerSurface
        as="div"
        class={cn(
          'relative min-w-0 touch:rounded-3xl touch:border touch:border-edge-muted touch:bg-composer touch:text-composer-ink',
          props.class
        )}
      >
        <SettingsSurfaceContext.Provider value={true}>
          {props.children}
        </SettingsSurfaceContext.Provider>
      </ComposerSurface>
    </Show>
  );
}

/**
 * Rows share a raised surface; nested cards do not add another box.
 * `inset="wide"` is for cards whose rows use the wider `px-6` inset (Settings →
 * Machines), so the dividers line up with their content.
 */
export function SettingsCard(props: {
  class?: string;
  inset?: 'standard' | 'wide';
  children: JSX.Element;
}) {
  const nested = useContext(SettingsSurfaceContext);
  return (
    <SettingsSurface
      class={cn(
        'overflow-hidden settings-row-dividers [--color-edge-divider:color-mix(in_srgb,var(--color-ink)_5%,transparent)]',
        props.inset === 'wide'
          ? '[&>*:not(:last-child)]:after:inset-x-6'
          : '[&>*:not(:last-child)]:after:inset-x-4',
        nested && '-mx-4',
        props.class
      )}
    >
      {props.children}
    </SettingsSurface>
  );
}

/**
 * A label (with optional sub-text) on the left and its control on the right.
 * When the pane is too narrow for both, the control wraps onto its own line
 * under the label instead of squeezing it. `align="start"` top-aligns the two
 * columns for taller controls.
 */
export function SettingsRow(props: {
  label: JSX.Element;
  /**
   * The settings search target, when the label is translated or not a plain
   * string. Defaults to the label.
   */
  target?: string;
  description?: JSX.Element;
  children?: JSX.Element;
  align?: 'center' | 'start';
  /** Hide the description on mobile, where the row is too cramped for it. */
  hideDescriptionOnMobile?: boolean;
  /**
   * Below a 460px container width, put the control on its own line beneath
   * the label/description even when both would fit side by side.
   * Requires an ancestor carrying `@container`.
   */
  stackOnNarrow?: boolean;
  /** Soften the label when the row is paused / disabled. */
  muted?: boolean;
  class?: string;
}) {
  return (
    <div
      data-settings-target={
        props.target
          ? settingsTarget(props.target)
          : typeof props.label === 'string'
            ? settingsTarget(props.label)
            : undefined
      }
      tabIndex={-1}
      class={cn(
        'scroll-mt-4 outline-none flex flex-wrap justify-between gap-x-4 gap-y-2 px-4 py-3 min-h-[56px]',
        props.align === 'start' ? 'items-start' : 'items-center',
        props.class
      )}
    >
      {/* The basis is the narrowest the label gets beside its control; below
          it the control wraps. It leaves a phone room for a label beside a
          compact field or a switch. */}
      <div
        class={cn(
          'flex min-w-0 grow basis-40 flex-col gap-0.5',
          props.stackOnNarrow && '@max-[460px]:basis-full'
        )}
      >
        <div
          class={cn('text-base', props.muted ? 'text-ink-muted' : 'text-ink')}
        >
          {props.label}
        </div>
        <Show when={props.description}>
          <div
            class={cn(
              'text-sm leading-relaxed text-ink/60',
              props.hideDescriptionOnMobile && 'mobile:hidden'
            )}
          >
            {props.description}
          </div>
        </Show>
      </div>
      <Show when={props.children}>
        <div
          class={cn(
            'flex max-w-full min-w-0 items-center gap-2 break-words [&_input]:max-w-full',
            // Stacked, the control spans the row so full-width controls
            // (sliders, selects) keep their length.
            props.stackOnNarrow
              ? '@max-[460px]:basis-full @[460px]:shrink-0 @[460px]:justify-end @[460px]:text-right'
              : 'shrink-0 justify-end text-right'
          )}
        >
          {props.children}
        </div>
      </Show>
    </div>
  );
}

/**
 * A radio choice rendered as a bordered card: a title and one-line description
 * beside the radio input. Used by the agent dialog's channel/share pickers and
 * the harness pairing dialog's Private/Team picker.
 */
export function ChoiceRow(props: {
  name: string;
  value: string;
  checked: boolean;
  title: string;
  description: string;
  suggested?: boolean;
  disabled?: boolean;
  /** Trailing content, e.g. a price or an action for an unavailable choice. */
  aside?: JSX.Element;
  onChange: () => void;
}) {
  return (
    <label
      class="flex min-w-0 items-start gap-3 rounded-lg border border-edge-muted has-checked:border-accent has-checked:bg-accent-bg"
      classList={{
        'cursor-not-allowed': props.disabled,
        'p-4': props.suggested,
        'p-3': !props.suggested,
      }}
    >
      <input
        type="radio"
        name={props.name}
        value={props.value}
        checked={props.checked}
        disabled={props.disabled}
        onChange={props.onChange}
        aria-label={props.title}
        class="mt-0.5 accent-accent"
        classList={{ 'opacity-50': props.disabled }}
      />
      <span class="min-w-0 flex-1" classList={{ 'opacity-50': props.disabled }}>
        <span class="flex flex-wrap items-center gap-2 text-sm font-medium text-ink">
          {props.title}
          <Show when={props.suggested}>
            <span class="rounded-full bg-ink/6 px-2 py-0.5 text-xs font-medium text-ink-muted">
              Suggested
            </span>
          </Show>
        </span>
        <span class="mt-0.5 block text-sm text-ink-muted">
          {props.description}
        </span>
      </span>
      <Show when={props.aside}>
        <span class="shrink-0 self-center text-right">{props.aside}</span>
      </Show>
    </label>
  );
}

/**
 * A row for an integration / service: a brand icon, a title + one-line
 * description, and a trailing action slot. Used by the Connected accounts and
 * MCP cards so every integration reads the same.
 */
export function IntegrationRow(props: {
  /** The brand icon, rendered at its native size inside a fixed slot. */
  icon?: JSX.Element;
  title: JSX.Element;
  /** Shown right after the title, e.g. a Beta badge. */
  badge?: JSX.Element;
  description?: JSX.Element;
  /** Proven facts under the description (e.g. connected accounts). Wraps. */
  facts?: JSX.Element;
  /** Lines under the facts (an outage, a nudge to reconnect). Wraps. */
  notices?: JSX.Element;
  /** Optional indicator shown right after the title (e.g. a connection dot). */
  status?: JSX.Element;
  /** Soften title and icon when the row is paused / disabled. */
  muted?: boolean;
  children?: JSX.Element;
  class?: string;
}) {
  return (
    <div class={cn('flex flex-wrap items-center gap-3 px-4 py-3', props.class)}>
      <Show when={props.icon}>
        <div
          class={cn(
            'flex size-9 shrink-0 items-center justify-center [&_svg]:size-6 [&_img]:size-6',
            props.muted && 'opacity-50'
          )}
        >
          {props.icon}
        </div>
      </Show>
      {/* The basis wraps actions below the text on narrow screens. */}
      <div class="flex-1 basis-48 min-w-0 flex flex-col gap-0.5">
        {/* With a badge, narrow rows wrap instead of truncating the title. */}
        <div
          class={cn(
            'flex items-center gap-2 min-w-0',
            props.badge && 'flex-wrap gap-y-1'
          )}
        >
          <div
            class={cn(
              'text-sm font-medium truncate',
              props.muted ? 'text-ink-muted' : 'text-ink'
            )}
          >
            {props.title}
          </div>
          {props.badge}
          <Show when={props.status}>{props.status}</Show>
        </div>
        <Show when={props.description}>
          <div class="text-sm leading-relaxed text-ink/60">
            {props.description}
          </div>
        </Show>
        <Show when={props.facts}>
          <div class="ph-no-capture text-xs text-ink-extra-muted">
            {props.facts}
          </div>
        </Show>
        {props.notices}
      </div>
      <Show when={props.children}>
        <div class="shrink-0 max-w-full flex flex-wrap items-center gap-2">
          {props.children}
        </div>
      </Show>
    </div>
  );
}

/** Quiet, compact actions for settings forms and account rows. */
export function SettingsButton(props: ButtonProps) {
  return (
    <Button
      variant="ghost"
      {...props}
      class={cn('rounded-full font-normal gap-1.5', props.class)}
    />
  );
}
