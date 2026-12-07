import { PhoneMenuChoice } from '@app/features/calendar/components/composer/phone-menu/PhoneMenuChoice';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { sheetRowButtonClasses } from '@components/app/mobile/SheetRow';
import { mobilePromptReach } from '@core/component/Toast/mobile-prompt-reach';
import CaretIcon from '@icon/system/regular/caret-down.svg';
import { Button, type ButtonProps, cn, ToggleSwitch } from '@ui';
import type { JSX } from 'solid-js';
import { createUniqueId, For, Show, splitProps } from 'solid-js';

/**
 * The phone settings pages' scroll area. Its end clears the dock, or a
 * persistent prompt (Enable notifications) where one reaches higher, so the
 * last rows can scroll out from under it.
 */
export function CalendarSettingsScroll(props: { children: JSX.Element }) {
  return (
    <div
      class="min-h-0 flex-1 overflow-y-auto px-3 pt-[var(--mobile-content-inset-top,0px)]"
      style={{
        'padding-bottom': `calc(var(--mobile-content-inset-bottom, 0px) + max(2rem, ${mobilePromptReach() + 16}px))`,
      }}
    >
      {props.children}
    </div>
  );
}

export function CalendarSettingsGroup(props: {
  title: string;
  children: JSX.Element;
}) {
  return (
    <section class="flex flex-col gap-3" aria-label={props.title}>
      <h2 class="px-4 text-xs font-medium text-ink-extra-muted">
        {props.title}
      </h2>
      <SheetGroup class="rounded-4xl bg-surface">{props.children}</SheetGroup>
    </section>
  );
}

export function CalendarSettingsRow(props: {
  label?: string;
  children: JSX.Element;
}) {
  return (
    <div class="flex min-h-14 min-w-0 items-center justify-between gap-3 px-4 py-2">
      {props.label && <span class="min-w-0 text-base">{props.label}</span>}
      {props.children}
    </div>
  );
}

/**
 * A row that is one button. Its padding and the button's 1px border put its
 * text on the other rows' `px-4` edge, and its end on theirs, at any root font
 * size (iOS Dynamic Type sets it).
 */
export function CalendarSettingsButtonRow(props: ButtonProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <Button
      variant="row"
      size="lg"
      fullWidth
      {...rest}
      class={sheetRowButtonClasses(
        cn(
          'whitespace-normal px-[calc(--spacing(4)-1px)] text-left',
          local.class
        )
      )}
    />
  );
}

export function CalendarSettingsSwitch(props: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <CalendarSettingsRow label={props.label}>
      <ToggleSwitch
        label={props.label}
        labelClass="sr-only"
        size="md"
        checked={props.checked}
        onChange={props.onChange}
      />
    </CalendarSettingsRow>
  );
}

export function CalendarSettingsSelect(props: {
  label: string;
  value?: string;
  options: { id: string; name: string; description?: string }[];
  disabled?: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onChange: (value: string) => void;
}) {
  const id = createUniqueId();
  const valueId = createUniqueId();
  let trigger: HTMLButtonElement | undefined;
  const close = () => {
    props.onOpenChange(false);
    trigger?.focus({ preventScroll: true });
  };
  return (
    <div
      onKeyDown={(event) => {
        if (event.key !== 'Escape' || !props.open) return;
        event.preventDefault();
        event.stopPropagation();
        close();
      }}
    >
      <CalendarSettingsButtonRow
        class="grid grid-cols-[minmax(0,1fr)_16px] gap-x-3"
        aria-label={props.label}
        aria-expanded={props.open && !props.disabled}
        aria-controls={id}
        aria-describedby={valueId}
        disabled={props.disabled}
        onClick={(event) => {
          trigger = event.currentTarget;
          props.onOpenChange(!props.open);
        }}
      >
        <span class="flex min-w-0 flex-wrap items-baseline gap-x-3">
          <span class="min-w-0 wrap-break-word">{props.label}</span>
          <span
            id={valueId}
            class="ml-auto min-w-0 wrap-break-word text-ink-muted"
          >
            {props.options.find((option) => option.id === props.value)?.name ??
              '…'}
          </span>
        </span>
        <CaretIcon class="size-4 text-ink-subtle" />
      </CalendarSettingsButtonRow>
      <Show when={props.open && !props.disabled}>
        <div id={id} class="pb-2 pl-[42px] pr-3">
          <For each={props.options}>
            {(option) => (
              <PhoneMenuChoice
                label={option.name}
                detail={option.description}
                selected={option.id === props.value}
                onChoose={() => {
                  props.onChange(option.id);
                  close();
                }}
              />
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
