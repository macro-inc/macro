import {
  type ComponentProps,
  createSignal,
  type JSX,
  Show,
  splitProps,
} from 'solid-js';

// Like the shell's phone sheet, the sidebar closes after a row click that
// doesn't call preventDefault; a fixture mounts it only while this is true.
const [sidebarOpen, setSidebarOpen] = createSignal(true);

export { sidebarOpen };

// The sidebar's list reads the shell only to close a phone overlay.
export function useViewShell() {
  return { aside: { isOverlay: () => false, collapse: () => {} } };
}
export const CollapsibleSection = {};
// The calendar list's rows: a plain disclosure button and its branch; the
// phone Booking links' and the Tasks list's plain rows, their icons, and the
// phone sidebar's frame around them.
export const ViewSidebar = {
  Root: (props: ComponentProps<'aside'>) => <aside {...props} />,
  Header: (props: ComponentProps<'div'>) => <div {...props} />,
  CloseButton: (props: ComponentProps<'button'>) => (
    <button type="button" aria-label="Close" {...props} />
  ),
  Title: (props: ComponentProps<'h2'>) => <h2 {...props} />,
  Content: (props: ComponentProps<'div'>) => <div {...props} />,
  Nav: (props: ComponentProps<'nav'>) => <nav {...props} />,
  Control: (props: ComponentProps<'button'>) => (
    <button type="button" {...props} />
  ),
  Item: (props: ComponentProps<'button'>) => {
    const [local, rest] = splitProps(props, ['onClick']);
    return (
      <button
        type="button"
        {...rest}
        onClick={(event) => {
          const handler = local.onClick;
          if (typeof handler === 'function') handler(event);
          else handler?.[0](handler[1], event);
          if (!event.defaultPrevented) setSidebarOpen(false);
        }}
      />
    );
  },
  Icon: (props: ComponentProps<'span'>) => (
    <span aria-hidden="true" {...props} />
  ),
  Branch: (props: { open: boolean; children: JSX.Element }) => (
    <Show when={props.open}>{props.children}</Show>
  ),
};
