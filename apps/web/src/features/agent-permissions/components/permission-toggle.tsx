import { Tabs } from '@ui/components/Tabs';
import { PERMISSION_STATES, type PermissionState } from '../core/model';
import { stateLabel } from './settings-wording';

/**
 * The three-way Allow / Ask / Deny switch every permission takes (design:
 * one segmented frame at the end of its row). It stays on the row's line at
 * any width; nothing is selected while a new exception waits for a choice.
 */
export function PermissionToggle(props: {
  /** Accessible name, e.g. "Read default permission". */
  label: string;
  value: PermissionState | undefined;
  disabled?: boolean;
  onChange: (state: PermissionState) => void;
}) {
  return (
    <Tabs
      aria-label={props.label}
      size="sm"
      touch="grouped"
      fullWidth
      class="w-44 shrink-0"
      options={PERMISSION_STATES.map((state) => ({
        value: state,
        label: stateLabel(state),
      }))}
      value={props.value}
      disabled={props.disabled}
      onChange={(state) => {
        if (state !== props.value) props.onChange(state);
      }}
    />
  );
}
