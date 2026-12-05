import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { openDocument } from '@core/component/LexicalMarkdown/component/core/BlockLink';
import { triggerFocusInput } from '@core/directive/focusInput';
import { openExternalUrl } from '@core/util/url';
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

type TextRowProps = {
  field: 'description' | 'location';
  resolveAppLink?: ComponentProps<typeof ComposerDescription>['resolveAppLink'];
};

/** A plain summary switches to an editor in the same value column. */
export function ComposerTextRow(props: TextRowProps) {
  const model = useCalendarComposer();
  const [editing, setEditing] = createSignal(false);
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
    const interaction = beginInteraction(
      props.field === 'description'
        ? 'calendar.composer.description.edit'
        : 'calendar.composer.location.edit'
    );
    try {
      setEditing(true);
      triggerFocusInput(
        () => (props.field === 'description' ? editor : input),
        button
      );
      if (props.field === 'description') {
        queueMicrotask(() => {
          if (!editor?.isConnected) return;
          const range = document.createRange();
          range.selectNodeContents(editor);
          range.collapse(false);
          const selection = window.getSelection();
          selection?.removeAllRanges();
          selection?.addRange(range);
        });
      }
    } finally {
      interaction.end();
    }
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
      onFocusOut={(event) => {
        if (
          !pressedMenu &&
          !menuTarget(event.relatedTarget) &&
          !root?.contains(event.relatedTarget as Node)
        )
          setEditing(false);
        pressedMenu = false;
      }}
    >
      <Show
        when={editing()}
        fallback={
          <div class="relative min-h-8 touch:min-h-11 rounded-lg not-touch:hover:bg-ink/6">
            <button
              ref={summary}
              type="button"
              aria-label={label()}
              class="absolute inset-0 w-full rounded-lg keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
              disabled={model.fieldIsDisabled(props.field)}
              onClick={(event) => reveal(event.currentTarget)}
            />
            <Show
              when={props.field === 'description' && value()}
              fallback={
                <div class="pointer-events-none flex min-h-8 touch:min-h-11 items-center px-3 py-1 text-sm">
                  <span
                    class="truncate"
                    classList={{ 'text-ink-extra-muted': !value() }}
                  >
                    {value() || label()}
                  </span>
                </div>
              }
            >
              <div
                class="pointer-events-none relative min-h-8 px-3 py-1 text-sm break-words [&_a]:pointer-events-auto [&_a]:text-link [&_a]:underline [&_ol]:list-decimal [&_ol]:pl-4 [&_ul]:list-disc [&_ul]:pl-4 [&_p+p]:mt-1"
                innerHTML={value()}
                onClick={openLink}
              />
            </Show>
          </div>
        }
      >
        <Show
          when={props.field === 'description'}
          fallback={
            <input
              ref={input}
              type="text"
              class="h-8 touch:h-11 w-full rounded-lg bg-ink/6 px-3 text-sm text-ink outline-none"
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
            class="rounded-lg bg-ink/6 px-3 py-1 [&_[data-slot=text-field-surface]]:!min-h-0 [&_[data-slot=text-field-surface]]:!border-0 [&_[data-slot=text-field-surface]]:!bg-transparent [&_[data-slot=text-field-surface]]:!p-0"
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
