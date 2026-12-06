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
import {
  parseMacroAppLink,
  sanitizeCalendarDescription,
} from '../../../utils/calendar-description';
import { ComposerDescription } from '../parts/ComposerDescription';
import { ComposerPlaceholder } from './ComposerSummary';

type TextRowProps = {
  field: 'description' | 'location';
  resolveAppLink?: ComponentProps<typeof ComposerDescription>['resolveAppLink'];
  /** Start with the editor open, unfocused. */
  defaultOpen?: boolean;
};

/** A plain summary switches to an editor in the same value column. */
export function ComposerTextRow(props: TextRowProps) {
  const model = useCalendarComposer();
  const [editing, setEditing] = createSignal(props.defaultOpen ?? false);
  let root: HTMLDivElement | undefined;
  let editor: HTMLDivElement | undefined;
  let input: HTMLInputElement | undefined;
  let summary: HTMLButtonElement | undefined;
  const closeEditor = () => {
    setEditing(false);
    queueMicrotask(() => summary?.focus({ preventScroll: true }));
  };
  let pressedMenu = false;
  const label = () =>
    t(
      props.field === 'description'
        ? 'calendar.addDescription'
        : 'calendar.addLocation'
    );
  const value = () =>
    props.field === 'description'
      ? sanitizeCalendarDescription(model.state().description)
      : model.state().location;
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
  const reveal = (button: HTMLButtonElement) => {
    setEditing(true);
    triggerFocusInput(
      () => (props.field === 'description' ? editor : input),
      button
    );
  };
  const openLink = (event: MouseEvent) => {
    const anchor =
      event.target instanceof Element
        ? event.target.closest('a[href]')
        : undefined;
    if (!(anchor instanceof HTMLAnchorElement)) return;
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
        when={editing()}
        fallback={
          <Show
            when={props.field === 'description' && value()}
            fallback={
              <ComposerPlaceholder
                ref={(element) => (summary = element)}
                name={props.field}
                label={label()}
                value={value()}
                disabled={model.fieldIsDisabled(props.field)}
                onOpen={() => summary && reveal(summary)}
              />
            }
          >
            {/* Links in the text open; the rest of the text edits. A button
              can't hold links, so the row button lies under the text. */}
            <div class="relative">
              <Button
                ref={(element) => (summary = element)}
                variant="row"
                size="summary"
                fullWidth
                class="absolute inset-0"
                aria-label={t('calendar.description')}
                disabled={model.fieldIsDisabled('description')}
                onClick={(event) => {
                  const interaction = beginInteraction(
                    'calendar.composer.description.open'
                  );
                  try {
                    reveal(event.currentTarget);
                  } finally {
                    interaction.end();
                  }
                }}
              />
              <div
                classList={{
                  'opacity-45': model.fieldIsDisabled('description'),
                }}
                class="pointer-events-none relative border border-transparent px-3 py-1 text-sm break-words [&_a]:pointer-events-auto [&_a]:text-link [&_a]:underline [&_ol]:list-decimal [&_ol]:pl-4 [&_ul]:list-disc [&_ul]:pl-4 [&_p+p]:mt-1"
                innerHTML={value()}
                onClick={openLink}
              />
            </div>
          </Show>
        }
      >
        <Show
          when={props.field === 'description'}
          fallback={
            <Input
              ref={input}
              variant="value"
              size="md"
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
          }
        >
          <div
            onKeyDown={(event) => {
              if (
                event.key !== 'Escape' ||
                event.defaultPrevented ||
                menuTarget(document.activeElement)
              )
                return;
              event.preventDefault();
              event.stopPropagation();
              closeEditor();
            }}
          >
            <ComposerDescription
              plain
              inputRef={(element) => (editor = element)}
              resolveAppLink={props.resolveAppLink}
            />
          </div>
        </Show>
      </Show>
    </div>
  );
}
