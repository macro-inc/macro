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
// The phone Calendar settings page's frame: its header bar over a column.
export const ViewShell = {
  Root: (props: { children: JSX.Element }) => (
    <div class="flex min-h-0 flex-1 flex-col">{props.children}</div>
  ),
  Main: (props: ComponentProps<'div'>) => (
    <div
      {...props}
      class={`flex min-h-0 flex-1 flex-col ${props.class ?? ''}`}
    />
  ),
  TopBar: (props: { navigation?: JSX.Element; children: JSX.Element }) => (
    <header class="flex h-12 shrink-0 items-center">
      {props.navigation}
      {props.children}
    </header>
  ),
  TopBarTitle: (props: { children: JSX.Element }) => (
    <div class="min-w-0 flex-1">{props.children}</div>
  ),
};
