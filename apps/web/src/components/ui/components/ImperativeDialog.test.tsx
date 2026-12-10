import { HoverCard } from '@core/component/HoverCard';
import { lazy } from '@core/util/lazy';
import { Dialog as KobalteDialog } from '@kobalte/core/dialog';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import {
  type Component,
  createMemo,
  createRoot,
  createSignal,
  getOwner,
  Suspense,
} from 'solid-js';
import {
  afterAll,
  afterEach,
  beforeAll,
  describe,
  expect,
  it,
  vi,
} from 'vitest';
import { Dialog } from './Dialog';
import { ImperativeDialogHost, openDialog } from './ImperativeDialog';

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('keyed imperative dialogs', () => {
  it('reuses simultaneous openers and permits reopening after dismissal', async () => {
    render(() => <ImperativeDialogHost />);
    const Dialog = () => <div role="dialog">Share</div>;
    const first = openDialog(Dialog, {}, { key: 'share:document:one' });
    const duplicate = openDialog(Dialog, {}, { key: 'share:document:one' });
    expect(duplicate).toBe(first);
    expect(screen.getAllByRole('dialog')).toHaveLength(1);
    first.close();
    expect(await duplicate.closed).toEqual({
      id: first.id,
      reason: 'programmatic',
    });
    const reopened = openDialog(Dialog, {}, { key: 'share:document:one' });
    expect(reopened.id).not.toBe(first.id);
    expect(screen.getAllByRole('dialog')).toHaveLength(1);
  });

  it('closes a reused dialog when its original component is disposed', async () => {
    render(() => <ImperativeDialogHost />);
    const Dialog = () => <div role="dialog">Share</div>;
    const { handle, dispose } = createRoot((dispose) => ({
      handle: openDialog(
        Dialog,
        {},
        { owner: getOwner(), key: 'share:document:two' }
      ),
      dispose,
    }));
    expect(openDialog(Dialog, {}, { key: 'share:document:two' })).toBe(handle);
    dispose();
    expect(await handle.closed).toEqual({
      id: handle.id,
      reason: 'owner-disposed',
    });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('keeps the app mounted while a lazy dialog loads', async () => {
    const pending = Promise.withResolvers<{ default: Component }>();
    const LazyDialog = lazy(() => pending.promise);
    render(() => (
      <Suspense fallback={<div>App loading</div>}>
        <main>App content</main>
        <ImperativeDialogHost />
      </Suspense>
    ));
    const app = screen.getByRole('main');
    openDialog(LazyDialog, {});
    await Promise.resolve();

    expect(app.isConnected).toBe(true);
    expect(screen.queryByText('App loading')).toBeNull();

    pending.resolve({ default: () => <div role="dialog">Loaded dialog</div> });
    expect((await screen.findByRole('dialog')).textContent).toBe(
      'Loaded dialog'
    );
    expect(screen.getByRole('main')).toBe(app);
  });
  it('closes dialogs when a memo owner reruns without changing identity', async () => {
    render(() => <ImperativeDialogHost />);
    const Dialog = () => <div role="dialog">Section</div>;
    const { owner, setSections, dispose } = createRoot((dispose) => {
      const [sections, setSections] = createSignal(true);
      const owner = createMemo(() => {
        sections();
        return getOwner();
      });
      return { owner, setSections, dispose };
    });
    try {
      const initialOwner = owner();
      const first = openDialog(Dialog, {}, { owner: initialOwner });
      setSections(false);
      expect(first.isOpen()).toBe(false);
      expect(screen.queryByRole('dialog')).toBeNull();
      expect(owner()).toBe(initialOwner);
      expect(await first.closed).toEqual({
        id: first.id,
        reason: 'owner-disposed',
      });

      const second = openDialog(Dialog, {}, { owner: owner() });
      setSections(true);
      expect(second.isOpen()).toBe(false);
      expect(await second.closed).toEqual({
        id: second.id,
        reason: 'owner-disposed',
      });
      expect(screen.queryByRole('dialog')).toBeNull();
    } finally {
      dispose();
    }
  });
});

describe('hover cards vs dialogs', () => {
  let presenceStyle: HTMLStyleElement;
  let originalScrollTo: typeof window.scrollTo;

  beforeAll(() => {
    presenceStyle = document.createElement('style');
    presenceStyle.textContent = '* { animation-name: none; }';
    document.head.append(presenceStyle);
    originalScrollTo = window.scrollTo;
    window.scrollTo = () => {};
  });

  afterAll(() => {
    presenceStyle.remove();
    window.scrollTo = originalScrollTo;
  });
  it('dismisses an open hover card when a dialog opens, ignores synthetic reopen on close, and reopens after pointer movement', async () => {
    vi.useFakeTimers();
    const [cardOpen, setCardOpen] = createSignal(false);
    const [dialogOpen, setDialogOpen] = createSignal(false);

    render(() => (
      <>
        <HoverCard
          open={cardOpen()}
          onOpenChange={setCardOpen}
          openDelay={100}
          trigger="Sender avatar"
          content={<div>Agent card actions</div>}
        />
        <Dialog
          open={dialogOpen()}
          onOpenChange={setDialogOpen}
          aria-label="Command menu"
        >
          <div>Menu results</div>
        </Dialog>
      </>
    ));

    const trigger = screen.getByText('Sender avatar');
    fireEvent(
      trigger,
      new MouseEvent('pointerenter', {
        screenX: 120,
        screenY: 200,
        clientX: 120,
        clientY: 200,
      })
    );
    await vi.advanceTimersByTimeAsync(150);
    expect(screen.getByText('Agent card actions')).toBeTruthy();

    setDialogOpen(true);
    expect(screen.getByRole('dialog', { name: 'Command menu' })).toBeTruthy();
    expect(cardOpen()).toBe(false);
    expect(screen.queryByText('Agent card actions')).toBeNull();

    // Closing the dialog exposes the trigger under a stationary cursor;
    // a synthetic pointerenter at the same coordinates must not reopen it.
    setDialogOpen(false);
    expect(screen.queryByRole('dialog')).toBeNull();
    fireEvent(
      trigger,
      new MouseEvent('pointerenter', {
        screenX: 120,
        screenY: 200,
        clientX: 120,
        clientY: 200,
      })
    );
    await vi.advanceTimersByTimeAsync(150);
    expect(screen.queryByText('Agent card actions')).toBeNull();

    // Moving the pointer and hovering again reopens the card normally.
    fireEvent(
      window,
      new MouseEvent('pointermove', {
        screenX: 10,
        screenY: 10,
        clientX: 10,
        clientY: 10,
      })
    );
    fireEvent(
      trigger,
      new MouseEvent('pointerenter', {
        screenX: 120,
        screenY: 200,
        clientX: 120,
        clientY: 200,
      })
    );
    await vi.advanceTimersByTimeAsync(150);
    expect(screen.getByText('Agent card actions')).toBeTruthy();
  });

  it('blocks a pending hover-card open timer when a dialog opens over its trigger', async () => {
    vi.useFakeTimers();
    const [dialogOpen, setDialogOpen] = createSignal(false);

    render(() => (
      <>
        <HoverCard
          openDelay={100}
          trigger="Mention chip"
          content={<div>Mention preview</div>}
        />
        <Dialog
          open={dialogOpen()}
          onOpenChange={setDialogOpen}
          aria-label="Command menu"
        >
          <div>Menu results</div>
        </Dialog>
      </>
    ));

    fireEvent(
      screen.getByText('Mention chip'),
      new MouseEvent('pointerenter', {
        screenX: 80,
        screenY: 80,
        clientX: 80,
        clientY: 80,
      })
    );
    await vi.advanceTimersByTimeAsync(50);
    setDialogOpen(true);
    await vi.advanceTimersByTimeAsync(150);

    expect(screen.getByRole('dialog', { name: 'Command menu' })).toBeTruthy();
    expect(screen.queryByText('Mention preview')).toBeNull();
  });

  it('allows a hover card opened inside a dialog and dismisses it when a second dialog opens', async () => {
    vi.useFakeTimers();
    const [secondOpen, setSecondOpen] = createSignal(false);

    render(() => (
      <>
        <Dialog open aria-label="Section settings">
          <HoverCard
            openDelay={100}
            trigger="Matching channels"
            content={<div>Matched list</div>}
          />
        </Dialog>
        <Dialog
          open={secondOpen()}
          onOpenChange={setSecondOpen}
          aria-label="Confirm action"
        >
          <div>Confirm body</div>
        </Dialog>
      </>
    ));

    fireEvent(
      screen.getByText('Matching channels'),
      new MouseEvent('pointerenter', {
        screenX: 200,
        screenY: 200,
        clientX: 200,
        clientY: 200,
      })
    );
    await vi.advanceTimersByTimeAsync(150);
    expect(screen.getByText('Matched list')).toBeTruthy();

    setSecondOpen(true);
    expect(screen.getByRole('dialog', { name: 'Confirm action' })).toBeTruthy();
    expect(screen.queryByText('Matched list')).toBeNull();
  });

  it('dismisses an open hover card when a raw modal Kobalte dialog opens', async () => {
    vi.useFakeTimers();
    const [launcherOpen, setLauncherOpen] = createSignal(false);

    render(() => (
      <>
        <HoverCard
          openDelay={100}
          trigger="Entity preview trigger"
          content={<div>Entity preview body</div>}
        />
        <KobalteDialog
          open={launcherOpen()}
          onOpenChange={setLauncherOpen}
          modal
        >
          <KobalteDialog.Portal>
            <KobalteDialog.Content aria-label="Create New">
              <button type="button">New document</button>
            </KobalteDialog.Content>
          </KobalteDialog.Portal>
        </KobalteDialog>
      </>
    ));

    fireEvent(
      screen.getByText('Entity preview trigger'),
      new MouseEvent('pointerenter', {
        screenX: 150,
        screenY: 150,
        clientX: 150,
        clientY: 150,
      })
    );
    await vi.advanceTimersByTimeAsync(150);
    expect(screen.getByText('Entity preview body')).toBeTruthy();

    setLauncherOpen(true);
    await vi.advanceTimersByTimeAsync(0);
    expect(screen.getByRole('dialog', { name: 'Create New' })).toBeTruthy();
    expect(screen.queryByText('Entity preview body')).toBeNull();
  });
});
