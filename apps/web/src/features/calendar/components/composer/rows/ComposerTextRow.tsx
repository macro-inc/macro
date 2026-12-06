import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { openDocument } from '@core/component/LexicalMarkdown/component/core/BlockLink';
import { triggerFocusInput } from '@core/directive/focusInput';
import { openExternalUrl } from '@core/util/url';
import { Input } from '@ui';
import { $getRoot, type LexicalEditor } from 'lexical';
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
};

/** A plain summary switches to an editor in the same value column. */
export function ComposerTextRow(props: TextRowProps) {
  const model = useCalendarComposer();
  const [editing, setEditing] = createSignal(props.defaultOpen ?? false);
  let root: HTMLDivElement | undefined;
  let editor: HTMLDivElement | undefined;
  let lexical: LexicalEditor | undefined;
  let input: HTMLInputElement | undefined;
  let summary: HTMLElement | undefined;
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
    // The description editor is already mounted: once Lexical has turned
    // editable, focus it with the caret at the end of the text.
    if (props.field === 'description')
      queueMicrotask(() => {
        editor?.focus({ preventScroll: true });
        lexical?.update(() => $getRoot().selectEnd());
      });
    else triggerFocusInput(() => input, source);
  };
  const descriptionDisabled = () => model.fieldIsDisabled('description');
  // At rest, links in the description open and a press anywhere else edits.
  const pressDescription = (event: MouseEvent) => {
    if (editing() || !(event.target instanceof Element)) return;
    const anchor = event.target.closest('a[href]');
    if (anchor instanceof HTMLAnchorElement) {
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
      return;
    }
    if (event.target.closest('[data-lexical-interactive]')) return;
    event.preventDefault();
    event.stopPropagation();
    if (descriptionDisabled() || !(event.currentTarget instanceof HTMLElement))
      return;
    const interaction = beginInteraction('calendar.composer.description.open');
    try {
      reveal(event.currentTarget);
    } finally {
      interaction.end();
    }
  };
  // At rest a press must not place a caret or select: opening puts the caret
  // at the end.
  const holdDescriptionPress = (event: MouseEvent) => {
    if (editing() || !(event.target instanceof Element)) return;
    if (!event.target.closest('a[href], [data-lexical-interactive]'))
      event.preventDefault();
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
            {/* The row's exact box, filled: the text doesn't move. */}
            <Input
              ref={input}
              variant="value"
              size="md"
              type="text"
              class="h-9 rounded-lg px-3 text-sm"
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
        {/* One editor at rest and editing, so the text renders and sits the
          same in both: read-only and unfilled at rest, a press opens it. */}
        <div
          ref={(element) => {
            summary = element;
            // Capture: Lexical stops presses inside it from bubbling.
            element.addEventListener('mousedown', holdDescriptionPress, true);
            element.addEventListener('click', pressDescription, true);
          }}
          role={editing() ? undefined : 'button'}
          tabIndex={editing() || descriptionDisabled() ? undefined : 0}
          aria-label={editing() ? undefined : t('calendar.description')}
          aria-disabled={descriptionDisabled() || undefined}
          classList={{ 'opacity-45': descriptionDisabled() }}
          class="rounded-lg outline-none"
          onKeyDown={(event) => {
            if (!editing()) {
              if (
                (event.key === 'Enter' || event.key === ' ') &&
                event.target === event.currentTarget &&
                !descriptionDisabled()
              ) {
                event.preventDefault();
                reveal(event.currentTarget);
              }
              return;
            }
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
            resting={!editing()}
            inputRef={(element) => (editor = element)}
            editorRef={(instance) => (lexical = instance)}
            resolveAppLink={props.resolveAppLink}
          />
        </div>
      </Show>
    </div>
  );
}
