import ArrowsOutIcon from '@icon/system/regular/arrows-out.svg';
import XIcon from '@icon/system/regular/x.svg';
import { type JSX, splitProps } from 'solid-js';
import { cn } from '../utils/classname';
import { Button, type ButtonProps } from './Button';
import { Layer } from './Layer';

type SlotProps = JSX.HTMLAttributes<HTMLDivElement>;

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
 * The property pill row. Its pills open menus one Layer above the row (Layer
 * contract), so the row sits at a split panel's depth wherever the composer
 * is hosted (split, popover split, or a dialog opened from a menu): its menus
 * are the standard depth 2. Pill faces don't read the layer surface.
 */
function Properties(props: SlotProps) {
  const [local, rest] = splitProps(props, ['class', 'children']);
  return (
    <div
      {...rest}
      class={cn(
        'flex min-h-7 flex-row flex-wrap items-center gap-2 text-sm m-px',
        local.class
      )}
    >
      <Layer depth={1}>{local.children}</Layer>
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
