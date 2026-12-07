import ArrowsOutIcon from '@icon/system/regular/arrows-out.svg';
import XIcon from '@icon/system/regular/x.svg';
import { type ComponentProps, type JSX, Show, splitProps } from 'solid-js';
import { cn } from '../utils/classname';
import { Button, type ButtonProps } from './Button';
import { Layer } from './Layer';

type SlotProps = JSX.HTMLAttributes<HTMLDivElement>;
type LayerDepth = ComponentProps<typeof Layer>['depth'];

/** Task and project composer layout; the split/popover host supplies the surface. */
function Root(props: SlotProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <div
      {...rest}
      class={cn(
        'portal-scope flex flex-col relative h-full max-h-full min-h-0 p-4 gap-4',
        local.class
      )}
    />
  );
}

function Header(props: SlotProps) {
  const [local, rest] = splitProps(props, ['class']);
  return <div {...rest} class={cn('flex items-center gap-1', local.class)} />;
}

type HeaderActionProps = Pick<
  ButtonProps,
  'disabled' | 'onClick' | 'onMouseDown'
>;

/** Shared expand action from the task composer header. */
function Expand(props: HeaderActionProps) {
  return (
    <Button
      {...props}
      variant="ghost"
      size="icon-md"
      tabIndex={-1}
      aria-label="Continue editing in split"
      tooltip="Continue editing in split"
    >
      <ArrowsOutIcon class="size-4 shrink-0 pointer-events-none" />
    </Button>
  );
}

/** Shared close action from the task composer header. */
function Close(props: HeaderActionProps) {
  return (
    <Button
      {...props}
      variant="ghost"
      size="icon-md"
      tabIndex={-1}
      aria-label="Close"
      tooltip="Close"
    >
      <XIcon class="size-4 shrink-0 pointer-events-none" />
    </Button>
  );
}

function Main(props: SlotProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <div
      {...rest}
      class={cn('flex-1 min-h-0 flex flex-col overflow-hidden', local.class)}
    />
  );
}

function Title(props: SlotProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <div
      {...rest}
      class={cn('shrink-0 flex gap-2 items-start px-2 mb-4', local.class)}
    />
  );
}

function Body(props: SlotProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <div
      {...rest}
      class={cn(
        'overflow-auto scrollbar-hidden mb-6 min-h-24 grow px-2',
        local.class
      )}
    />
  );
}

/**
 * The property pill row. Its pills open menus one Layer above it, so a host
 * whose own depth doesn't match what it paints (a popover split's depth-0
 * Panel, a dialog opened from a menu) passes `depth={1}`, a split panel's
 * depth, to give its pill menus the standard depth 2, as the calendar
 * composer pins its own Layer. Omit it to inherit the host's depth.
 */
function Properties(props: SlotProps & { depth?: LayerDepth }) {
  const [local, rest] = splitProps(props, ['class', 'children', 'depth']);
  return (
    <div
      {...rest}
      class={cn(
        'flex min-h-7 flex-row flex-wrap items-center gap-2 text-sm m-px',
        local.class
      )}
    >
      <Show when={local.depth !== undefined} fallback={local.children}>
        <Layer depth={local.depth}>{local.children}</Layer>
      </Show>
    </div>
  );
}

function Footer(props: SlotProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <div
      {...rest}
      class={cn('shrink-0 flex justify-between items-end gap-2', local.class)}
    />
  );
}

function Submit(props: ButtonProps & { hasContent: boolean }) {
  const [local, rest] = splitProps(props, [
    'class',
    'children',
    'hasContent',
    'variant',
    'tooltip',
  ]);
  return (
    <Button
      {...rest}
      variant={local.variant ?? 'primary'}
      class={local.class}
      tooltip={
        local.tooltip ?? {
          content: local.children,
          shortcut: 'cmd+enter',
        }
      }
    >
      {local.children}
    </Button>
  );
}

export const EntityComposer = {
  Root,
  Header,
  Expand,
  Close,
  Main,
  Title,
  Body,
  Properties,
  Footer,
  Submit,
};
