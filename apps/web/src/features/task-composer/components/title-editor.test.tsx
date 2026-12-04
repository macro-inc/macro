import { Dialog } from '@app/components/ui/components/Dialog';
import { focusPopoverInput } from '@components/app/split-layout/utils/focusPopoverInput';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ComposeTaskTitleEditor } from './title-editor';

// Browsers reflect `autofocus` to its attribute on every element; jsdom does
// so only on form controls, so the popover would not find the title.
const autofocusProperty = Object.getOwnPropertyDescriptor(
  HTMLElement.prototype,
  'autofocus'
);

beforeEach(() => {
  vi.useFakeTimers();
  Object.defineProperty(HTMLElement.prototype, 'autofocus', {
    configurable: true,
    get(this: HTMLElement) {
      return this.hasAttribute('autofocus');
    },
    set(this: HTMLElement, value: boolean) {
      this.toggleAttribute('autofocus', value);
    },
  });
  vi.stubGlobal('scrollTo', vi.fn());
  // The editor attaches once a ResizeObserver reports its element connected.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(private readonly callback: ResizeObserverCallback) {}
      observe() {
        queueMicrotask(() => this.callback([], this as never));
      }
      unobserve() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  if (autofocusProperty) {
    Object.defineProperty(
      HTMLElement.prototype,
      'autofocus',
      autofocusProperty
    );
  } else {
    Reflect.deleteProperty(HTMLElement.prototype, 'autofocus');
  }
});

const ESCAPE = { key: 'Escape', code: 'Escape', keyCode: 27 };

// Kobalte applies its default initial focus on the next timer, after child onMount.
const initialFocusApplied = () => vi.advanceTimersByTimeAsync(20);

function openPopoverComposer(releaseEscape?: boolean) {
  const onOpenChange = vi.fn();
  const [container, setContainer] = createSignal<HTMLDivElement>();
  let panel: HTMLDivElement | undefined;
  render(() => (
    <Dialog
      open
      onOpenChange={onOpenChange}
      contentRef={(element) => {
        panel = element;
      }}
      onOpenAutoFocus={(event) => focusPopoverInput(event, panel ?? null)}
    >
      <Dialog.Title>New task</Dialog.Title>
      <div tabIndex={-1} ref={setContainer}>
        <button type="button">No template</button>
        <ComposeTaskTitleEditor
          value={() => ''}
          onChange={() => {}}
          disabled={() => false}
          containerRef={container}
          autofocus
          releaseEscape={releaseEscape}
        />
      </div>
    </Dialog>
  ));
  return { onOpenChange, container };
}

it('keeps a new task title focused after the popover applies initial focus', async () => {
  openPopoverComposer();
  screen.getByRole('dialog');
  await initialFocusApplied();
  expect(document.activeElement).toBe(
    screen.getByRole('textbox', { name: 'Title' })
  );
});

it('lets Escape in the title close the popover around it', async () => {
  const { onOpenChange } = openPopoverComposer(true);
  screen.getByRole('dialog');
  await initialFocusApplied();
  const title = screen.getByRole('textbox', { name: 'Title' });
  title.focus();
  fireEvent.keyDown(title, ESCAPE);
  expect(onOpenChange).toHaveBeenCalledWith(false);
});

it('moves focus from the title to its composer on Escape elsewhere', async () => {
  const [container, setContainer] = createSignal<HTMLDivElement>();
  render(() => (
    <div tabIndex={-1} ref={setContainer} data-testid="composer">
      <ComposeTaskTitleEditor
        value={() => ''}
        onChange={() => {}}
        disabled={() => false}
        containerRef={container}
        autofocus
      />
    </div>
  ));
  await initialFocusApplied();
  const title = screen.getByRole('textbox', { name: 'Title' });
  title.focus();
  fireEvent.keyDown(title, ESCAPE);
  expect(document.activeElement).toBe(screen.getByTestId('composer'));
});
