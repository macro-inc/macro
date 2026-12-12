import { t } from '@app/lib/i18n';
import ArrowsOutIcon from '@icon/system/regular/arrows-out.svg';
import XIcon from '@icon/system/regular/x.svg';
import { type ComponentProps, type JSX, splitProps } from 'solid-js';
import { cn } from '../utils/classname';
import { Button, type ButtonProps } from './Button';
import { LayerScope } from './Layer';

type SlotProps = JSX.HTMLAttributes<HTMLDivElement>;
type ScopeDepth = ComponentProps<typeof LayerScope>['depth'];

/**
 * Task and project composer layout; the split/popover host supplies the
 * surface. `depth` sets the Layer depth that nested layers in the composer
 * (menus, popovers, hover cards, nested Layers) measure from. A host whose
 * depth doesn't match what it paints (a popover split's depth-0 Panel, a
 * dialog opened from a menu) passes `depth={1}`, a split panel's depth, so its
 * menus are the standard depth 2. It adds no data-depth marker (`LayerScope`),
 * so nothing in the composer changes colour. Omit it to inherit.
 */
function Root(props: SlotProps & { depth?: ScopeDepth }) {
  const [local, rest] = splitProps(props, ['class', 'children', 'depth']);
  return (
    <div
      {...rest}
      class={cn(
        'portal-scope flex flex-col relative h-full max-h-full min-h-0 p-4 gap-4',
        local.class
      )}
    >
      {local.depth === undefined ? (
        local.children
      ) : (
        <LayerScope depth={local.depth}>{local.children}</LayerScope>
      )}
    </div>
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
      aria-label={t('common.continueInSplit')}
      tooltip={t('common.continueInSplit')}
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
      aria-label={t('common.close')}
      tooltip={t('common.close')}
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

function Properties(props: SlotProps) {
  const [local, rest] = splitProps(props, ['class']);
  return (
    <div
      {...rest}
      class={cn(
        'flex min-h-7 flex-row flex-wrap items-center gap-2 text-sm m-px',
        local.class
      )}
    />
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
