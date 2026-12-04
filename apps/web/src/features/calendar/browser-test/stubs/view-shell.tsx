import { type ComponentProps, type JSX, Show } from 'solid-js';

// The sidebar's list reads the shell only to close a phone overlay.
export function useViewShell() {
  return { aside: { isOverlay: () => false, collapse: () => {} } };
}
export const CollapsibleSection = {};
// The calendar list's rows: a plain disclosure button and its branch; the
// phone Booking links' and the Tasks list's plain rows, and their icons.
export const ViewSidebar = {
  Control: (props: ComponentProps<'button'>) => (
    <button type="button" {...props} />
  ),
  Item: (props: ComponentProps<'button'>) => (
    <button type="button" {...props} />
  ),
  Icon: (props: ComponentProps<'span'>) => (
    <span aria-hidden="true" {...props} />
  ),
  Branch: (props: { open: boolean; children: JSX.Element }) => (
    <Show when={props.open}>{props.children}</Show>
  ),
};
