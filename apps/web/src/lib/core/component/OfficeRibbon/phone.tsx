/**
 * The office ribbon on a phone, as PowerPoint, Excel and Word for iPhone lay
 * it out: a bar of a few large buttons at the bottom of the editor, each
 * opening a sheet of a ribbon tab's commands drawn as tiles (`RibbonSheet`),
 * with the ribbon's tabs above them. The bars sit in the page's flow (not
 * floating over content), so their actions are plain ghost buttons.
 */

import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { Tabs } from '@ui';
import { Button, type ButtonProps } from '@ui/components/Button';
import { type JSX, Show, splitProps } from 'solid-js';
import { RibbonSheet } from './controls';
import type { RibbonTab } from './ribbon';

/**
 * While text is being edited, a press on these bars and sheets must leave
 * the keyboard on the text (the desktop ribbon does the same).
 */
export function holdPhoneFocus(keepFocus: () => boolean) {
  return (e: Event) => {
    if (!keepFocus()) return;
    const target = e.target as HTMLElement;
    if (
      target instanceof HTMLInputElement ||
      target instanceof HTMLSelectElement
    )
      return;
    e.preventDefault();
  };
}

/** A bottom sheet that leaves the keyboard on the text being edited. */
export function OfficeSheet(props: {
  keepFocus: boolean;
  label: string;
  testId: string;
  onClose: () => void;
  children: JSX.Element;
}) {
  const hold = holdPhoneFocus(() => props.keepFocus);
  return (
    <MobileDrawer
      open
      onOpenChange={(open) => !open && props.onClose()}
      restoreFocus
      trapFocus={!props.keepFocus}
      onInitialFocus={(e: Event) => {
        if (props.keepFocus) e.preventDefault();
      }}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Content
          opaque
          aria-label={props.label}
          data-testid={props.testId}
          maxHeight={60}
          targetHeight={45}
          onPointerDown={hold}
          onMouseDown={hold}
        >
          <MobileDrawer.Handle class="pb-1" />
          <MobileDrawer.Title class="sr-only">{props.label}</MobileDrawer.Title>
          {props.children}
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}

/** A ribbon tab's commands in a sheet, with the ribbon's tabs above them. */
export function OfficeCommandSheet(props: {
  tabs: RibbonTab[];
  activeTab: string;
  onTabChange: (id: string) => void;
  keepFocus: boolean;
  testId: string;
  onClose: () => void;
  /**
   * Wraps the tab's content in a context its controls read; the content is
   * a function so that it is created inside the context.
   */
  provide?: (content: () => JSX.Element) => JSX.Element;
}) {
  const current = () =>
    props.tabs.find((t) => t.id === props.activeTab) ?? props.tabs[0];
  const content = () => (
    // The ribbon's own tab, laid out as tiles in sections.
    <div role="toolbar" aria-label={current()?.label} class="px-3 pb-3">
      <Show when={current()?.id} keyed>
        {(_id) => <RibbonSheet>{current()?.content()}</RibbonSheet>}
      </Show>
    </div>
  );
  return (
    <OfficeSheet
      keepFocus={props.keepFocus}
      label="Commands"
      testId={props.testId}
      onClose={props.onClose}
    >
      <div class="shrink-0 px-3 pb-2">
        <Tabs
          aria-label="Ribbon"
          variant="pills"
          wrap
          size="sm"
          options={props.tabs.map((t) => ({
            value: t.id,
            label: t.label,
          }))}
          value={current()?.id}
          onChange={props.onTabChange}
        />
      </div>
      <MobileDrawer.ScrollBody>
        {props.provide ? props.provide(content) : content()}
      </MobileDrawer.ScrollBody>
    </OfficeSheet>
  );
}

/** The editor's bottom bar on a phone: a few large buttons, spread out. */
export function OfficePhoneBar(props: {
  keepFocus: boolean;
  testId: string;
  children: JSX.Element;
}) {
  const hold = holdPhoneFocus(() => props.keepFocus);
  return (
    <div
      role="toolbar"
      aria-label="Edit"
      class="flex h-14 shrink-0 items-center justify-around border-edge-muted border-t bg-panel px-2 pb-[var(--safe-bottom,0px)]"
      data-testid={props.testId}
      onPointerDown={hold}
      onMouseDown={hold}
    >
      {props.children}
    </div>
  );
}

/** A button of the phone's bottom bar: its icon (24px), named by its label. */
export function OfficePhoneButton(
  props: Omit<ButtonProps, 'children' | 'size' | 'variant'> & {
    label: string;
    icon: JSX.Element;
  }
) {
  const [local, rest] = splitProps(props, ['label', 'icon']);
  return (
    <Button aria-label={local.label} size="icon-lg" variant="ghost" {...rest}>
      {local.icon}
    </Button>
  );
}
