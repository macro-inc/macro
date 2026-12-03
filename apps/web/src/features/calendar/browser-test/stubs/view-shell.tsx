import { type ComponentProps, type JSX, Show } from 'solid-js';

// The sidebar's list reads the shell only to close a phone overlay.
export function useViewShell() {
  return { aside: { isOverlay: () => false, collapse: () => {} } };
}
export const CollapsibleSection = {};
// The calendar list's rows: a plain disclosure button and its branch; a
// Tasks row's button and its icon slot.
export const ViewSidebar = {
  Control: (props: ComponentProps<'button'>) => (
    <button type="button" {...props} />
  ),
  Item: (props: ComponentProps<'button'>) => (
    <button
      type="button"
      class="flex h-8 w-full items-center gap-2 ps-8 text-sm"
      {...props}
    />
  ),
  Icon: () => <span class="size-4" />,
  Branch: (props: { open: boolean; children: JSX.Element }) => (
    <Show when={props.open}>{props.children}</Show>
  ),
};
