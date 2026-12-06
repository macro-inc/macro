import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { openDocument } from '@core/component/LexicalMarkdown/component/core/BlockLink';
import { triggerFocusInput } from '@core/directive/focusInput';
import { openExternalUrl } from '@core/util/url';
import { Button, Input } from '@ui';
import {
  type ComponentProps,
  createSignal,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { parseMacroAppLink } from '../../../utils/calendar-description';
import { ComposerDescription } from '../parts/ComposerDescription';
import { ComposerPlaceholder } from './ComposerSummary';

type TextRowProps = {
  field: 'description' | 'location';
  resolveAppLink?: ComponentProps<typeof ComposerDescription>['resolveAppLink'];
  /** Start with the editor open, unfocused. */
  defaultOpen?: boolean;
  /** A phone sheet's row: 44px, the text on the row's value column, no fill. */
  sheet?: boolean;
};

/** A plain summary switches to an editor in the same value column. */
export function ComposerTextRow(props: TextRowProps) {
  const model = useCalendarComposer();
  const [editing, setEditing] = createSignal(props.defaultOpen ?? false);
  let root: HTMLDivElement | undefined;
  let input: HTMLInputElement | undefined;
  let summary: HTMLButtonElement | undefined;
  const closeEditor = () => {
    setEditing(false);
    queueMicrotask(() => summary?.focus({ preventScroll: true }));
  };
  let pressedMenu = false;
  const label = () => t('calendar.addLocation');
  const value = () => model.state().location;
  const menuTarget = (target: EventTarget | null) =>
    target instanceof Element &&
    !!target.closest(
      '.menu-surface:not([data-calendar-composer-surface]):not([data-calendar-tool-composer]), [data-lexical-interactive], [role="listbox"], [role="menu"], [data-kb-portal]'
    );
  onMount(() => {
    const pointerDown = (event: PointerEvent) => {
      pressedMenu = !!menuTarget(event.target);
      if (
        editing() &&
        root &&
        !root.contains(event.target as Node) &&
        !pressedMenu
      )
        setEditing(false);
    };
    document.addEventListener('pointerdown', pointerDown, true);
    onCleanup(() =>
      document.removeEventListener('pointerdown', pointerDown, true)
    );
  });
  const reveal = (source: HTMLElement) => {
    setEditing(true);
    triggerFocusInput(() => input, source);
  };
  const descriptionDisabled = () => model.fieldIsDisabled('description');
  const restingLink = (event: MouseEvent) => {
    if (editing() || !(event.target instanceof Element)) return undefined;
    const anchor = event.target.closest('a[href]');
    return anchor instanceof HTMLAnchorElement ? anchor : undefined;
  };
  // At rest a link opens instead of placing the caret in it.
  const holdLinkPress = (event: MouseEvent) => {
    if (restingLink(event)) event.preventDefault();
  };
  const openLink = (event: MouseEvent) => {
    const anchor = restingLink(event);
    if (!anchor) return;
    event.preventDefault();
    event.stopPropagation();
    const target = parseMacroAppLink(anchor.href);
    if (target)
      openDocument(
        target.blockName,
        target.documentId,
        undefined,
        event.shiftKey
      );
    else openExternalUrl(anchor.href);
  };
  return (
    <div
      ref={root}
      data-optional-field={props.field}
      class="w-full"
      // Focus leaving for another control closes the editor (Tab). A focusout
      // with no next target is the opened summary unmounting, or the window
      // losing focus; outside presses close through the pointerdown above.
      onFocusOut={(event) => {
        const next = event.relatedTarget;
        if (
          next instanceof Node &&
          !pressedMenu &&
          !menuTarget(next) &&
          !root?.contains(next)
        )
          setEditing(false);
        pressedMenu = false;
      }}
    >
      <Show
        when={props.field === 'description'}
        fallback={
          <Show
            when={editing()}
            fallback={
              <Show
                when={props.sheet}
                fallback={
                  <ComposerPlaceholder
                    ref={(element) => (summary = element)}
                    name="location"
                    label={label()}
                    value={value()}
                    disabled={model.fieldIsDisabled(props.field)}
                    onOpen={() => summary && reveal(summary)}
                  />
                }
              >
                <Button
                  ref={(element: HTMLButtonElement) => {
                    summary = element;
                  }}
                  variant="row"
                  size="sheet-row"
                  fullWidth
                  class="justify-start px-0 text-left"
                  aria-label={value() ? undefined : label()}
                  disabled={model.fieldIsDisabled(props.field)}
                  onClick={() => {
                    beginInteraction('calendar.composer.location.open').end();
                    if (summary) reveal(summary);
                  }}
                >
                  <span
                    class="min-w-0 truncate"
                    classList={{ 'text-ink-extra-muted': !value() }}
                  >
                    {value() || label()}
                  </span>
                </Button>
              </Show>
            }
          >
            {/* The row's exact box, filled: the text doesn't move. */}
            <Input
              ref={input}
              variant={props.sheet ? 'bare' : 'value'}
              size="field"
              class={
                props.sheet
                  ? 'h-11 rounded-none px-0 text-base'
                  : 'rounded-lg text-sm keyboard:focus-visible:ring-0 not-touch:enabled:hover:overlay-button-tertiary-hover'
              }
              type="text"
              aria-label={t('calendar.location')}
              placeholder={label()}
              value={model.state().location}
              disabled={model.fieldIsDisabled('location')}
              onInput={(event) =>
                model.controller.setField('location', event.currentTarget.value)
              }
              onKeyDown={(event) => {
                if (event.key !== 'Escape' && event.key !== 'Enter') return;
                event.preventDefault();
                event.stopPropagation();
                closeEditor();
              }}
            />
          </Show>
        }
      >
        {/* One editor, always a text box, so the text renders and sits the
          same at rest and editing: focusing it edits, and only the fill
          changes. Escape steps to the next control, which ends editing. */}
        <div
          ref={(element) => {
            // Capture: Lexical stops presses inside it from bubbling.
            element.addEventListener('mousedown', holdLinkPress, true);
            element.addEventListener('click', openLink, true);
          }}
          classList={{ 'opacity-45': descriptionDisabled() }}
          onFocusIn={() => {
            if (editing()) return;
            beginInteraction('calendar.composer.description.open').end();
            setEditing(true);
          }}
        >
          <ComposerDescription
            resting={!editing()}
            sheet={props.sheet}
            resolveAppLink={props.resolveAppLink}
          />
        </div>
      </Show>
    </div>
  );
}
