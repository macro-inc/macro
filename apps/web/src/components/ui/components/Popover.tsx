import { Popover as KobaltePopover } from '@kobalte/core/popover';
import { type ComponentProps, type JSX, splitProps } from 'solid-js';
import { cn } from '../utils/classname';
import { ButtonGroupBoundary } from './ButtonGroup';
import { Dropdown } from './Dropdown';
import type { SurfaceProps } from './Surface';

/*
<Popover>
  <Popover.Trigger as={Button}>Display</Popover.Trigger>
  <Popover.Content>
    <Popover.Title class="sr-only">Display options</Popover.Title>
    <Popover.Section></Popover.Section>
  </Popover.Content>
</Popover>
*/

export type PopoverProps = ComponentProps<typeof KobaltePopover>;
export type PopoverContentProps = ComponentProps<
  typeof KobaltePopover.Content
> & {
  depth?: SurfaceProps['depth'];
};
export type PopoverSectionProps = JSX.HTMLAttributes<HTMLDivElement>;

function PopoverRoot(props: PopoverProps) {
  return <KobaltePopover gutter={4} {...props} />;
}

function PopoverContent(props: PopoverContentProps) {
  const [local, rest] = splitProps(props, ['class', 'children']);
  return (
    <KobaltePopover.Portal>
      <KobaltePopover.Content
        as={Dropdown.ContentFrame}
        class={cn(
          'max-w-[min(var(--kb-popper-content-available-width),calc(100vw-1rem))] max-h-(--kb-popper-content-available-height) overflow-y-auto text-ink outline-none',
          local.class
        )}
        {...rest}
      >
        <div class="flex flex-col divide-y divide-edge-divider">
          <ButtonGroupBoundary>{local.children}</ButtonGroupBoundary>
        </div>
      </KobaltePopover.Content>
    </KobaltePopover.Portal>
  );
}

function PopoverSection(props: PopoverSectionProps) {
  const [local, rest] = splitProps(props, ['class']);
  return <div {...rest} class={cn('flex flex-col gap-2 p-3', local.class)} />;
}

/**
 * An anchored, non-modal panel that holds form controls: tabs, selects,
 * switches. It opens from its trigger and closes on Escape or an outside
 * click. Content owns the portal and the menu surface; Sections pad their
 * controls and are divided from each other.
 *
 * @do Name the panel with Popover.Title (class="sr-only" when the trigger already says it).
 * @do Put controls in Popover.Section, one per group of related settings.
 * @do Render the trigger as a Button with Popover.Trigger as={Button}.
 * @dont Use for a list of actions or choices; that is a Dropdown.
 * @dont Use for a hover preview (HoverCard) or a task that blocks the page (Dialog).
 * @dont Give Content a fill, border, or shadow, or wrap it in another Portal.
 */
export const Popover = Object.assign(PopoverRoot, {
  Trigger: KobaltePopover.Trigger,
  Content: PopoverContent,
  Section: PopoverSection,
  Title: KobaltePopover.Title,
  Description: KobaltePopover.Description,
});
