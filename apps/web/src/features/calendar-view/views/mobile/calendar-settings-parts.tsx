import { PhoneInlineChoice } from '@components/app/mobile/PhoneInlineChoice';
import { PhoneInlineContent } from '@components/app/mobile/PhoneInlineContent';
import { PhoneInlineTrigger } from '@components/app/mobile/PhoneInlineTrigger';
import { ToggleSwitch } from '@ui';
import type { JSX } from 'solid-js';
import { createUniqueId, For, Show } from 'solid-js';

export function CalendarSettingsGroup(props: {
  title: string;
  children: JSX.Element;
}) {
  return (
    <section class="flex flex-col gap-3" aria-label={props.title}>
      <h2 class="px-4 text-xs font-medium text-ink-extra-muted">
        {props.title}
      </h2>
      <div class="bg-surface rounded-4xl p-1">{props.children}</div>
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
      <PhoneInlineTrigger
        title={props.label}
        showLabel
        value={
          <span class="text-ink-muted">
            {props.options.find((option) => option.id === props.value)?.name ??
              '…'}
          </span>
        }
        opened={props.open && !props.disabled}
        controls={id}
        disabled={props.disabled}
        onClick={(button) => {
          trigger = button;
          props.onOpenChange(!props.open);
        }}
      />
      <Show when={props.open && !props.disabled}>
        <PhoneInlineContent id={id}>
          <For each={props.options}>
            {(option) => (
              <PhoneInlineChoice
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
        </PhoneInlineContent>
      </Show>
    </div>
  );
}
