/**
 * Shared frame and shell for right-side office editor panes: docked beside
 * the editor on desktop (`SidePaneFrame`) or switched via `PaneFrameContext`
 * to a bottom sheet on phones (`SheetPaneFrame`).
 */

import X from '@icon/system/regular/x.svg';
import { Button } from '@ui/components/Button';
import { cn } from '@ui/utils/classname';
import {
  type Accessor,
  type Component,
  children,
  createContext,
  type JSX,
  Show,
  useContext,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';

/** What a pane frame draws: a side pane's title, actions, tabs, and body. */
export interface PaneFrameProps {
  title: string;
  /** Accessible name for the pane landmark; defaults to `title`. */
  ariaLabel?: string;
  testId?: string;
  /** Accessible label and tooltip for the desktop close button; defaults to `"Close"`. */
  closeLabel?: string;
  /** Desktop side pane width: `"default"` (`w-80`) or `"wide"` (`w-96`). */
  width?: 'default' | 'wide';
  onClose: () => void;
  /** Callback ref for the pane's outer element. */
  ref?: (el: HTMLElement) => void;
  /** Buttons beside the title (for example, a New action). */
  actions?: JSX.Element;
  /** A pinned row under the title, such as pane tabs or a toolbar. */
  tabs?: JSX.Element;
  children: JSX.Element;
}

/** A pane docked on the right side of an office editor (desktop and wide tablets). */
export function SidePaneFrame(props: PaneFrameProps) {
  const closeLabel = () => props.closeLabel ?? 'Close';
  return (
    <aside
      ref={(el) => props.ref?.(el)}
      class={cn(
        'flex shrink-0 flex-col border-edge-muted border-l bg-panel',
        props.width === 'wide' ? 'w-96' : 'w-80'
      )}
      data-testid={props.testId}
      aria-label={props.ariaLabel ?? props.title}
    >
      <div class="flex h-10 shrink-0 items-center justify-between gap-2 pr-2 pl-4">
        <h2 class="min-w-0 flex-1 truncate font-semibold text-ink text-sm">
          {props.title}
        </h2>
        {props.actions}
        <Button
          aria-label={closeLabel()}
          tooltip={closeLabel()}
          size="icon-sm"
          variant="ghost"
          onClick={() => props.onClose()}
        >
          <X class="size-4 shrink-0" />
        </Button>
      </div>
      <Show when={props.tabs}>
        <div class="shrink-0 border-edge-muted border-b px-3 pb-2">
          {props.tabs}
        </div>
      </Show>
      <div class="flex min-h-0 flex-1 flex-col overflow-y-auto">
        {props.children}
      </div>
    </aside>
  );
}

/**
 * How side panes are framed: docked beside the document by default, or
 * switched by the block's entry to `SheetPaneFrame` on phones and narrow
 * touch tablets.
 */
export const PaneFrameContext = createContext<
  Accessor<Component<PaneFrameProps>>
>(() => SidePaneFrame);

/** A right-side pane: title, close button, optional tabs, and scrolling body. */
export function PaneShell(props: PaneFrameProps) {
  const frame = useContext(PaneFrameContext);
  const tabs = children(() => props.tabs);
  const actions = children(() => props.actions);
  return (
    <Dynamic
      component={frame()}
      title={props.title}
      ariaLabel={props.ariaLabel}
      testId={props.testId}
      closeLabel={props.closeLabel}
      width={props.width}
      onClose={props.onClose}
      ref={props.ref}
      actions={actions()}
      tabs={tabs()}
    >
      {props.children}
    </Dynamic>
  );
}
