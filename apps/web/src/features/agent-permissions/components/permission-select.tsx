import { Select } from '@ui';

export type PermissionOption = { id: string; name: string };

/**
 * The pill menu every permission takes (design: 176px, Allow ✓ / Ask /
 * Deny). Full width when the table stacks on a narrow pane.
 */
export function PermissionSelect(props: {
  /** Accessible name, e.g. "Read default permission". */
  label: string;
  options: readonly PermissionOption[];
  value: string | undefined;
  placeholder?: string;
  disabled?: boolean;
  onChange: (id: string) => void;
}) {
  return (
    <Select<PermissionOption>
      class="w-44 shrink-0 @max-[480px]:w-full"
      options={[...props.options]}
      optionValue="id"
      optionTextValue="name"
      value={props.options.find((option) => option.id === props.value) ?? null}
      onChange={(option) => {
        if (option && option.id !== props.value) props.onChange(option.id);
      }}
      disabled={props.disabled}
      placeholder={props.placeholder}
      disallowEmptySelection
    >
      <Select.Trigger aria-label={props.label} class="px-2.5 text-sm">
        <Select.Value<PermissionOption>>
          {(state) => state.selectedOption().name}
        </Select.Value>
        <Select.Icon />
      </Select.Trigger>
      <Select.Content
        class="min-w-44 max-w-[calc(100vw-1rem)]"
        portalScope="local"
      >
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}
