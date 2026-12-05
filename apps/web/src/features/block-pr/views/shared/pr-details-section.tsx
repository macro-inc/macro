import { CollapsibleSection } from '@app/components/view-shell';
import { createSignal, type JSX, Show } from 'solid-js';

export function PrDetailsSection(props: {
  title: string;
  count?: number;
  summary?: JSX.Element;
  headerAction?: JSX.Element;
  children: JSX.Element;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  sectionRef?: (element: HTMLElement) => void;
}) {
  const [localOpen, setLocalOpen] = createSignal(true);
  const open = () => props.open ?? localOpen();
  const setOpen = (next: boolean) => {
    if (props.open === undefined) setLocalOpen(next);
    props.onOpenChange?.(next);
  };
  return (
    <CollapsibleSection.Root
      ref={(element: HTMLDivElement) => props.sectionRef?.(element)}
      open={open()}
      onOpenChange={setOpen}
    >
      <CollapsibleSection.Header>
        <CollapsibleSection.Trigger>
          <span class="min-w-0 truncate">{props.title}</span>
          <CollapsibleSection.Indicator />
          <span class="flex-1" />
          <Show when={props.summary !== undefined || props.count !== undefined}>
            <span class="shrink-0 text-xs font-normal text-ink-muted">
              {props.summary ?? props.count}
            </span>
          </Show>
        </CollapsibleSection.Trigger>
        {props.headerAction}
      </CollapsibleSection.Header>
      <CollapsibleSection.Content>{props.children}</CollapsibleSection.Content>
    </CollapsibleSection.Root>
  );
}
