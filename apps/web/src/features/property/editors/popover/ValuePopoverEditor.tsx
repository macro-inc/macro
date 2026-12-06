import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import XIcon from '@icon/system/regular/x.svg';
import { Checkbox } from '@ui';
import {
  type ComponentProps,
  createSignal,
  For,
  Match,
  onMount,
  Show,
  Switch,
} from 'solid-js';
import { NUMBER_DECIMAL_PLACES } from '../../constants';
import { useProperty } from '../../core/context';
import type { Property, PropertyApiValues } from '../../types';
import { formatPropertyValue } from '../../utils/formatting';
import {
  addLinkValue,
  linkValueErrorMessage,
  removeLinkValue,
} from '../../utils/linkValues';
import { getLinkValues } from '../../utils/typeGuards';
import { EditorPopover } from './EditorPopover';
import { PopoverEditor } from './PopoverEditor';

const INPUT_CLASS =
  'h-8 w-full min-w-0 rounded-md border border-edge-muted bg-transparent px-2 text-sm text-ink outline-none placeholder:text-ink-placeholder focus:border-accent';

/**
 * `PopoverEditor` that also edits text, number, link and checkbox properties
 * in a popover under their chip, for rows that show those as chips rather
 * than editable fields. Escape closes without saving, so a property just
 * added keeps no value.
 */
export function ValuePopoverEditor(
  props: ComponentProps<typeof PopoverEditor>
) {
  const ctx = useProperty();
  const type = () => ctx.property().valueType;
  return (
    <Switch fallback={<PopoverEditor {...props} />}>
      <Match when={type() === 'STRING' || type() === 'NUMBER'}>
        <Show when={ctx.editorOpen()}>
          <TextValueEditor />
        </Show>
      </Match>
      <Match when={type() === 'LINK'}>
        <Show when={ctx.editorOpen()}>
          <LinkValueEditor />
        </Show>
      </Match>
      <Match when={type() === 'BOOLEAN'}>
        <Show when={ctx.editorOpen()}>
          <BooleanValueEditor />
        </Show>
      </Match>
    </Switch>
  );
}

/** Saves after the editor closes; the root shows the value meanwhile. */
function useCloseAndSave() {
  const ctx = useProperty();
  return (value: PropertyApiValues) => {
    const property = ctx.property();
    ctx.closeEditor();
    const save = ctx.onSave?.(property, value);
    // The mutation reports a failed save.
    if (save) fireAndForget(save, 'property-value-popover');
  };
}

function focusOnOpen(element: () => HTMLElement | undefined) {
  // Kobalte focuses the menu once it mounts; take focus after it.
  onMount(() => {
    requestAnimationFrame(() => element()?.focus());
  });
}

/** A text or number value as its field shows it for editing. */
function editableText(property: Property) {
  if (property.value == null) return '';
  // Numbers are edited unformatted: the parser takes no grouping commas.
  if (property.valueType === 'NUMBER') return String(property.value);
  return formatPropertyValue(property, property.value as string);
}

function TextValueEditor() {
  const ctx = useProperty();
  const property = ctx.property();
  const isNumber = property.valueType === 'NUMBER';
  const initial = editableText(property);
  const [text, setText] = createSignal(initial);
  const [error, setError] = createSignal<string>();
  const closeAndSave = useCloseAndSave();
  let input: HTMLInputElement | undefined;
  focusOnOpen(() => input);

  const commit = () => {
    const trimmed = text().trim();
    if (trimmed === initial) {
      ctx.closeEditor();
      return;
    }
    if (!isNumber) {
      closeAndSave({ valueType: 'STRING', value: trimmed || null });
      return;
    }
    const number = Number(trimmed);
    if (trimmed && !Number.isFinite(number)) {
      setError(t('propertyPopover.invalidNumber'));
      return;
    }
    closeAndSave({
      valueType: 'NUMBER',
      value: trimmed ? parseFloat(number.toFixed(NUMBER_DECIMAL_PLACES)) : null,
    });
  };

  return (
    <EditorPopover class="w-70 p-2 gap-1.5">
      <input
        ref={input}
        type="text"
        inputMode={isNumber ? 'decimal' : 'text'}
        aria-label={property.displayName}
        aria-invalid={error() ? true : undefined}
        class={INPUT_CLASS}
        placeholder={
          isNumber
            ? t('propertyPopover.numberPlaceholder')
            : t('propertyPopover.textPlaceholder')
        }
        value={text()}
        onInput={(event) => {
          setText(event.currentTarget.value);
          setError(undefined);
        }}
        onKeyDown={(event) => {
          if (event.isComposing || event.keyCode === 229) return;
          if (event.key === 'Enter') {
            event.preventDefault();
            commit();
          }
          // Kobalte's menu typeahead would take the typed letters.
          event.stopPropagation();
        }}
      />
      <Show when={error()}>
        {(message) => (
          <p role="alert" class="px-1 text-xs text-failure-ink">
            {message()}
          </p>
        )}
      </Show>
    </EditorPopover>
  );
}

function LinkValueEditor() {
  const ctx = useProperty();
  const property = () => ctx.property();
  const links = () => getLinkValues(property());
  // One link is edited in place; several take a new one at a time.
  const initial = property().isMultiSelect ? '' : (links()[0] ?? '');
  const [text, setText] = createSignal(initial);
  const [error, setError] = createSignal<string>();
  const closeAndSave = useCloseAndSave();
  let input: HTMLInputElement | undefined;
  focusOnOpen(() => input);

  const commit = () => {
    const typed = text().trim();
    if (typed === initial) {
      ctx.closeEditor();
      return;
    }
    if (!typed) {
      // Only a single link gets here: emptying the field clears it.
      if (!property().isMultiSelect) {
        closeAndSave({ valueType: 'LINK', values: null });
      } else ctx.closeEditor();
      return;
    }
    const next = addLinkValue(
      property().isMultiSelect ? links() : [],
      typed,
      property().isMultiSelect
    );
    if (next.isErr()) {
      setError(linkValueErrorMessage(next.error));
      return;
    }
    closeAndSave({ valueType: 'LINK', values: next.value });
  };

  const remove = (url: string) => {
    const save = ctx.onSave?.(property(), {
      valueType: 'LINK',
      values: removeLinkValue(links(), url),
    });
    if (save) fireAndForget(save, 'property-value-popover');
  };

  return (
    <EditorPopover class="w-70 p-2 gap-1.5">
      <Show when={property().isMultiSelect && links().length > 0}>
        <ul class="flex flex-col gap-0.5">
          <For each={links()}>
            {(url) => (
              <li class="flex items-center gap-1 rounded-md px-1 text-ink-muted">
                <span class="min-w-0 flex-1 truncate">{url}</span>
                <button
                  type="button"
                  class="shrink-0 rounded-sm p-1 hover:bg-hover hover:text-ink"
                  aria-label={t('propertyPopover.removeLink', { url })}
                  onClick={() => remove(url)}
                  // The menu would cancel Tab, trapping focus on this button.
                  onKeyDown={(event) => {
                    if (event.key === 'Tab') event.stopPropagation();
                  }}
                >
                  <XIcon class="size-3" />
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <input
        ref={input}
        type="url"
        aria-label={property().displayName}
        aria-invalid={error() ? true : undefined}
        class={INPUT_CLASS}
        placeholder={t('propertyPopover.linkPlaceholder')}
        value={text()}
        onInput={(event) => {
          setText(event.currentTarget.value);
          setError(undefined);
        }}
        onKeyDown={(event) => {
          if (event.isComposing || event.keyCode === 229) return;
          if (event.key === 'Enter') {
            event.preventDefault();
            commit();
          }
          event.stopPropagation();
        }}
      />
      <Show when={error()}>
        {(message) => (
          <p role="alert" class="px-1 text-xs text-failure-ink">
            {message()}
          </p>
        )}
      </Show>
    </EditorPopover>
  );
}

function BooleanValueEditor() {
  const ctx = useProperty();
  const property = ctx.property();
  const checked = property.value === true;
  const closeAndSave = useCloseAndSave();
  let button: HTMLButtonElement | undefined;
  focusOnOpen(() => button);

  return (
    <EditorPopover class="w-70 p-1.5">
      <button
        ref={button}
        type="button"
        role="menuitemcheckbox"
        aria-checked={checked}
        class="flex h-8 w-full items-center gap-2 rounded-md px-2 text-left text-ink outline-none hover:bg-hover focus-visible:bg-hover"
        onClick={() => closeAndSave({ valueType: 'BOOLEAN', value: !checked })}
      >
        <Checkbox checked={checked} tabIndex={-1} aria-hidden="true" />
        <span class="min-w-0 flex-1 truncate">{property.displayName}</span>
      </button>
    </EditorPopover>
  );
}
