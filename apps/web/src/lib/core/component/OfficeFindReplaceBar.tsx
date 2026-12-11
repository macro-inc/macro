import CaretDown from '@icon/system/regular/caret-down.svg';
import CaretUp from '@icon/system/regular/caret-up.svg';
import MagnifyingGlass from '@icon/system/regular/magnifying-glass.svg';
import Swap from '@icon/system/regular/swap.svg';
import X from '@icon/system/regular/x.svg';
import { InputGroup } from '@ui/components/InputGroup';
import { Toolbar } from '@ui/components/Toolbar';
import { cn } from '@ui/utils/classname';
import { createEffect, type JSX, on, onMount, Show } from 'solid-js';
import { match } from 'ts-pattern';
import {
  type FindReplaceKeyField,
  resolveOfficeFindReplaceKey,
} from './officeFindReplace';

export type OfficeFindReplaceTestIds = {
  root?: string;
  findInput?: string;
  status?: string;
  replaceToggle?: string;
  replaceInput?: string;
  replaceButton?: string;
  replaceAllButton?: string;
};

export type OfficeFindReplaceBarProps = {
  query: string;
  onQueryChange: (value: string) => void;
  replacement?: string;
  onReplacementChange?: (value: string) => void;
  /** Live status text (e.g. match count, "No results", or replace summary). */
  status: string;
  /** Optional secondary feedback line shown below the controls. */
  notice?: string;
  /** Whether previous/next match navigation is enabled. */
  canNavigate: boolean;
  onPrev: () => void;
  onNext: () => void;
  onClose: () => void;
  /** Whether replace controls are available (omit or false when read-only). */
  canEdit?: boolean;
  /** Whether the replace input row is currently expanded. */
  replacing?: boolean;
  onToggleReplace?: () => void;
  canReplace?: boolean;
  canReplaceAll?: boolean;
  onReplace?: () => void;
  onReplaceAll?: () => void;
  /** Optional editor-specific search options (e.g. Match case, Whole words). */
  options?: JSX.Element;
  /** Indicates an async search is in flight. */
  searching?: boolean;
  /** Floats the bar top-right inside its container with mobile safe-area inset. */
  floating?: boolean;
  /** Bumps when the find input should refocus and select its text. */
  focusTrigger?: number;
  /** Focus the find input automatically on mount. Defaults to true. */
  onMountFocus?: boolean;
  /** Callback ref to the underlying find `<input>` element. */
  findInputRef?: (el: HTMLInputElement) => void;
  /** Optional custom handler for Cmd/Ctrl+F while focus is inside the bar. */
  onFindShortcut?: () => void;
  /** Accessible name for the `role="search"` landmark. */
  ariaLabel?: string;
  /** Accessible label for the find input. */
  findAriaLabel?: string;
  findPlaceholder?: string;
  replacePlaceholder?: string;
  replaceAriaLabel?: string;
  prevLabel?: string;
  nextLabel?: string;
  closeLabel?: string;
  replaceButtonLabel?: string;
  replaceAllButtonLabel?: string;
  testIds?: OfficeFindReplaceTestIds;
  /** Extra attributes for callers that maintain custom `data-*` selectors. */
  rootAttrs?: Record<string, string | undefined>;
  findInputAttrs?: Record<string, string | undefined>;
  statusAttrs?: Record<string, string | undefined>;
  replaceToggleAttrs?: Record<string, string | undefined>;
  replaceInputAttrs?: Record<string, string | undefined>;
  replaceButtonAttrs?: Record<string, string | undefined>;
  replaceAllButtonAttrs?: Record<string, string | undefined>;
  class?: string;
};

/** Keeps the caret in the active field when clicking bar icon controls. */
const keepFieldFocus = (event: MouseEvent) => event.preventDefault();

/**
 * Shared floating find-and-replace bar for office editors.
 * Owns chrome, keyboard handling, focus management, and token styling;
 * callers supply search/replace state and any editor-specific option toggles.
 */
export function OfficeFindReplaceBar(props: OfficeFindReplaceBarProps) {
  let searchInput: HTMLInputElement | undefined;

  const focusFind = (select = false) => {
    searchInput?.focus();
    if (select) searchInput?.select();
  };

  onMount(() => {
    if (props.onMountFocus !== false) {
      focusFind(true);
    }
  });

  createEffect(
    on(
      () => props.focusTrigger,
      (trigger) => {
        if (trigger === undefined) return;
        queueMicrotask(() => focusFind(true));
      },
      { defer: true }
    )
  );

  const canShowReplaceToggle = () =>
    Boolean(props.canEdit && props.onToggleReplace);
  const showReplaceRow = () => Boolean(props.canEdit && props.replacing);

  const handleKeyDown = (event: KeyboardEvent, field: FindReplaceKeyField) => {
    event.stopPropagation();
    const action = resolveOfficeFindReplaceKey(event, field);
    if (!action) return;

    event.preventDefault();
    match(action)
      .with('close', () => props.onClose())
      .with('focus-find', () => {
        if (props.onFindShortcut) props.onFindShortcut();
        else focusFind(true);
      })
      .with('next', () => props.onNext())
      .with('prev', () => props.onPrev())
      .with('replace', () => {
        if (props.canReplace) props.onReplace?.();
      })
      .exhaustive();
  };

  const prevLabel = () => props.prevLabel ?? 'Previous match';
  const nextLabel = () => props.nextLabel ?? 'Next match';
  const closeLabel = () => props.closeLabel ?? 'Close find bar';
  const replaceToggleLabel = () =>
    props.replacing ? 'Hide replace' : 'Replace';
  const findPlaceholder = () => props.findPlaceholder ?? 'Find';
  const replacePlaceholder = () => props.replacePlaceholder ?? 'Replace with';

  return (
    <Toolbar
      size="icon-sm"
      orientation="vertical"
      role="search"
      aria-orientation={undefined}
      aria-label={props.ariaLabel ?? 'Find and replace'}
      data-find-bar=""
      data-testid={props.testIds?.root}
      class={cn(
        'w-[min(25rem,calc(100vw-1.5rem))] gap-1.5 p-1.5 shadow-md',
        props.floating &&
          'absolute top-2 right-3 z-20 max-w-[calc(100%-1.5rem)] touch:top-[calc(var(--mobile-content-inset-top,0)+0.5rem)]',
        props.class
      )}
      onKeyDown={(event) => handleKeyDown(event, 'bar')}
      onPointerDown={(event) => event.stopPropagation()}
      {...props.rootAttrs}
    >
      <div class="flex items-center gap-1">
        <InputGroup size="sm" class="h-7 min-w-0 flex-1 touch:h-9">
          <InputGroup.Addon>
            <MagnifyingGlass
              class={cn(
                'size-3.5 shrink-0',
                props.searching && 'animate-pulse text-accent'
              )}
            />
          </InputGroup.Addon>
          <InputGroup.Input
            ref={(el) => {
              searchInput = el;
              props.findInputRef?.(el);
            }}
            type="text"
            placeholder={findPlaceholder()}
            aria-label={props.findAriaLabel ?? findPlaceholder()}
            data-testid={props.testIds?.findInput}
            value={props.query}
            spellcheck={false}
            onInput={(event) => props.onQueryChange(event.currentTarget.value)}
            onKeyDown={(event) => handleKeyDown(event, 'find')}
            {...props.findInputAttrs}
          />
          <InputGroup.Addon
            align="inline-end"
            class={cn(!props.status && 'pe-0')}
          >
            <span
              role="status"
              aria-live="polite"
              data-testid={props.testIds?.status}
              class="whitespace-nowrap text-xs text-ink-muted tabular-nums"
              {...props.statusAttrs}
            >
              {props.status}
            </span>
          </InputGroup.Addon>
        </InputGroup>

        <Toolbar.Button
          aria-label={prevLabel()}
          tooltip={{ content: prevLabel(), shortcut: 'Shift+Enter' }}
          disabled={!props.canNavigate}
          onMouseDown={keepFieldFocus}
          onClick={() => props.onPrev()}
        >
          <CaretUp class="size-3.5 shrink-0 pointer-events-none" />
        </Toolbar.Button>
        <Toolbar.Button
          aria-label={nextLabel()}
          tooltip={{ content: nextLabel(), shortcut: 'Enter' }}
          disabled={!props.canNavigate}
          onMouseDown={keepFieldFocus}
          onClick={() => props.onNext()}
        >
          <CaretDown class="size-3.5 shrink-0 pointer-events-none" />
        </Toolbar.Button>

        <Show when={canShowReplaceToggle()}>
          <Toolbar.Button
            aria-label={replaceToggleLabel()}
            tooltip={replaceToggleLabel()}
            aria-pressed={Boolean(props.replacing)}
            data-testid={props.testIds?.replaceToggle}
            onMouseDown={keepFieldFocus}
            onClick={() => props.onToggleReplace?.()}
            {...props.replaceToggleAttrs}
          >
            <Swap class="size-3.5 shrink-0 pointer-events-none" />
          </Toolbar.Button>
        </Show>

        <Toolbar.Button
          aria-label={closeLabel()}
          tooltip={{ content: closeLabel(), shortcut: 'Escape' }}
          onMouseDown={keepFieldFocus}
          onClick={() => props.onClose()}
        >
          <X class="size-3.5 shrink-0 pointer-events-none" />
        </Toolbar.Button>
      </div>

      <Show when={showReplaceRow()}>
        <div class="flex items-center gap-1">
          <InputGroup size="sm" class="h-7 min-w-0 flex-1 touch:h-9">
            <InputGroup.Input
              type="text"
              placeholder={replacePlaceholder()}
              aria-label={props.replaceAriaLabel ?? replacePlaceholder()}
              data-testid={props.testIds?.replaceInput}
              value={props.replacement ?? ''}
              spellcheck={false}
              onInput={(event) =>
                props.onReplacementChange?.(event.currentTarget.value)
              }
              onKeyDown={(event) => handleKeyDown(event, 'replace')}
              {...props.replaceInputAttrs}
            />
          </InputGroup>
          <Toolbar.Button
            size="sm"
            variant="secondary"
            disabled={!props.canReplace}
            data-testid={props.testIds?.replaceButton}
            onClick={() => props.onReplace?.()}
            {...props.replaceButtonAttrs}
          >
            {props.replaceButtonLabel ?? 'Replace'}
          </Toolbar.Button>
          <Toolbar.Button
            size="sm"
            variant="secondary"
            disabled={!props.canReplaceAll}
            data-testid={props.testIds?.replaceAllButton}
            onClick={() => props.onReplaceAll?.()}
            {...props.replaceAllButtonAttrs}
          >
            {props.replaceAllButtonLabel ?? 'All'}
          </Toolbar.Button>
        </div>
      </Show>

      <Show when={props.options}>
        <div class="flex flex-wrap items-center gap-1">{props.options}</div>
      </Show>

      <Show when={props.notice}>
        <p aria-live="polite" class="px-1 text-xs text-ink-muted">
          {props.notice}
        </p>
      </Show>
    </Toolbar>
  );
}
