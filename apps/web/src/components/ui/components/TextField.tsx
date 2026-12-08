import { TextField as KobalteTextField } from '@kobalte/core/text-field';
import { mergeRefs } from '@solid-primitives/refs';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import type { ComponentProps, ValidComponent } from 'solid-js';
import { For, Match, Switch, splitProps } from 'solid-js';
import { cn } from '../utils/classname';
import { Input, type InputProps, inputOutlineFocusClasses } from './Input';

// Adapted from hngngn/shadcn-solid's MIT-licensed TextField primitive.
// The slot API follows our compound-component convention and the visual
// treatment uses Macro's semantic, layer-aware tokens.

export type TextFieldProps<T extends ValidComponent = 'div'> = ComponentProps<
  typeof KobalteTextField<T>
>;

function TextFieldRoot<T extends ValidComponent = 'div'>(
  props: TextFieldProps<T>
) {
  const [local, rest] = splitProps(props as TextFieldProps, ['class']);

  return (
    <KobalteTextField
      data-slot="text-field"
      class={cn('grid w-full gap-1.5', local.class)}
      {...rest}
    />
  );
}

export type TextFieldInputProps = ComponentProps<
  typeof KobalteTextField.Input<typeof Input>
> &
  InputProps;

function TextFieldInput(props: TextFieldInputProps) {
  const [local, rest] = splitProps(props as TextFieldInputProps, ['class']);

  return (
    <KobalteTextField.Input<typeof Input>
      as={Input}
      data-slot="text-field-input"
      class={local.class}
      {...rest}
    />
  );
}

export type TextFieldTextAreaProps<T extends ValidComponent = 'textarea'> =
  ComponentProps<typeof KobalteTextField.TextArea<T>> & {
    /** Borderless, auto-growing title treatment used by composer headings. */
    variant?: 'default' | 'title' | 'embedded';
  };

function TextFieldTextArea<T extends ValidComponent = 'textarea'>(
  props: TextFieldTextAreaProps<T>
) {
  const [local, rest] = splitProps(props as TextFieldTextAreaProps, [
    'class',
    'variant',
    'ref',
  ]);
  // Kobalte sizes an auto-resizing textarea only when its value changes, so
  // one measured before its container had a width stays too tall. Where
  // there is nothing to observe with (a DOM test), it keeps Kobalte's sizing.
  let textarea: HTMLTextAreaElement | undefined;
  let measuredWidth = 0;
  if (typeof ResizeObserver !== 'undefined')
    createResizeObserver(
      () => (rest.autoResize ? textarea : undefined),
      ({ width }) => {
        if (!textarea || width === measuredWidth) return;
        measuredWidth = width;
        fitTextAreaHeight(textarea);
      }
    );

  const treatment = () => {
    if (local.variant === 'title')
      return 'min-h-8 max-h-24 overflow-y-auto border-0 bg-transparent p-0 text-2xl font-semibold leading-8';
    if (local.variant === 'embedded')
      return 'min-h-10 border-0 bg-transparent px-0 py-1.5 text-sm';
    return 'min-h-20 rounded-xl border border-edge-frame bg-control not-touch:elevated px-2.5 py-2 text-base transition-[border-color,box-shadow] duration-120 motion-reduce:transition-none';
  };
  return (
    <KobalteTextField.TextArea
      data-slot="text-field-textarea"
      ref={mergeRefs((element: HTMLTextAreaElement) => {
        textarea = element;
      }, local.ref)}
      class={cn(
        'flex w-full resize-none text-ink caret-current outline-none',
        treatment(),
        'placeholder:text-ink-placeholder',
        // Borderless treatments mark focus with the caret alone.
        (local.variant ?? 'default') === 'default' && inputOutlineFocusClasses,
        'aria-invalid:border-failure aria-invalid:ring-2 aria-invalid:ring-failure/20',
        'disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50',
        local.class
      )}
      {...rest}
    />
  );
}

/** Kobalte's own measure: the content height plus the borders. */
function fitTextAreaHeight(element: HTMLTextAreaElement) {
  const overflow = element.style.overflow;
  element.style.overflow = 'hidden';
  element.style.height = 'auto';
  element.style.height = `${element.scrollHeight + element.offsetHeight - element.clientHeight}px`;
  element.style.overflow = overflow;
}

/** Shared quiet field surface for native and rich-text composer inputs. */
function TextFieldSurface(props: ComponentProps<'div'>) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <div
      {...rest}
      class={cn(
        'min-h-12 w-full rounded-lg border border-transparent bg-control px-2.5 py-1 text-sm text-ink keyboard:has-focus-visible:border-input-focus',
        local.class
      )}
    />
  );
}
export type TextFieldLabelProps<T extends ValidComponent = 'label'> =
  ComponentProps<typeof KobalteTextField.Label<T>>;

function TextFieldLabel<T extends ValidComponent = 'label'>(
  props: TextFieldLabelProps<T>
) {
  const [local, rest] = splitProps(props as TextFieldLabelProps, ['class']);

  return (
    <KobalteTextField.Label
      data-slot="text-field-label"
      class={cn(
        'text-sm font-medium text-ink select-none',
        'data-disabled:pointer-events-none data-disabled:cursor-not-allowed data-disabled:text-ink-disabled',
        'data-invalid:text-failure',
        local.class
      )}
      {...rest}
    />
  );
}

export type TextFieldError = { message?: string } | undefined;

export type TextFieldErrorMessageProps<T extends ValidComponent = 'div'> =
  ComponentProps<typeof KobalteTextField.ErrorMessage<T>> & {
    errors?: TextFieldError[];
  };

function TextFieldErrorMessage<T extends ValidComponent = 'div'>(
  props: TextFieldErrorMessageProps<T>
) {
  const [local, rest] = splitProps(props as TextFieldErrorMessageProps, [
    'class',
    'errors',
    'children',
  ]);
  const uniqueErrors = () => [
    ...new Map(local.errors?.map((error) => [error?.message, error])).values(),
  ];

  return (
    <KobalteTextField.ErrorMessage
      data-slot="text-field-error-message"
      class={cn('text-xs text-failure', local.class)}
      {...rest}
    >
      <Switch
        fallback={
          <ul class="ml-4 flex list-disc flex-col gap-1">
            <For each={uniqueErrors()}>
              {(error) => <li>{error?.message}</li>}
            </For>
          </ul>
        }
      >
        <Match when={local.children}>{local.children}</Match>
        <Match when={!local.errors?.length}>{null}</Match>
        <Match when={uniqueErrors().length === 1}>
          {uniqueErrors()[0]?.message}
        </Match>
      </Switch>
    </KobalteTextField.ErrorMessage>
  );
}

export type TextFieldDescriptionProps<T extends ValidComponent = 'div'> =
  ComponentProps<typeof KobalteTextField.Description<T>>;

function TextFieldDescription<T extends ValidComponent = 'div'>(
  props: TextFieldDescriptionProps<T>
) {
  const [local, rest] = splitProps(props as TextFieldDescriptionProps, [
    'class',
  ]);

  return (
    <KobalteTextField.Description
      data-slot="text-field-description"
      class={cn('text-xs text-ink-subtle', local.class)}
      {...rest}
    />
  );
}

/**
 * An accessible text input or textarea composed from Kobalte slots and styled
 * with the app's layer-aware form-control tokens.
 *
 * @do Put `TextField.Label`, the control, and any description or error inside
 *   the same root so Kobalte wires their accessible relationships.
 * @do Set `validationState="invalid"` on the root; `TextField.Input` and
 *   `TextField.TextArea` receive `aria-invalid` automatically.
 * @do Use `TextField.TextArea autoResize` for growing multiline input.
 * @dont Do not add manual `id`, `for`, or `aria-describedby` attributes when
 *   the slots share a root.
 * @dont Do not use TextField for search with suggestions or fixed-choice
 *   values; use the appropriate combobox or Select primitive.
 */
export const TextField = Object.assign(TextFieldRoot, {
  Description: TextFieldDescription,
  ErrorMessage: TextFieldErrorMessage,
  Input: TextFieldInput,
  Label: TextFieldLabel,
  Surface: TextFieldSurface,
  TextArea: TextFieldTextArea,
});
