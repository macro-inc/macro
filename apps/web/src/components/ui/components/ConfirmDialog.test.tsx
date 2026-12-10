import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createRoot, createSignal, getOwner, type ParentProps } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ConfirmDialog, confirmDialog } from './ConfirmDialog';
import { ImperativeDialogHost } from './ImperativeDialog';

const mobile = vi.hoisted(() => ({ value: true }));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => mobile.value }));
vi.mock('@ui', () => ({
  cn: (...values: unknown[]) => values.filter(Boolean).join(' '),
  Layer: (props: ParentProps) => props.children,
}));

beforeEach(() => {
  mobile.value = true;
  vi.useFakeTimers();
  vi.stubGlobal('scrollTo', vi.fn());
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe = vi.fn();
      unobserve = vi.fn();
      disconnect = vi.fn();
    }
  );
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('controlled confirmation', () => {
  it.each([false, true])(
    'uses ghost/danger actions with mobile=%s',
    (isMobile) => {
      mobile.value = isMobile;
      render(() => (
        <ConfirmDialog
          title="Confirm change"
          open
          tone="danger"
          onOpenChange={() => {}}
          onConfirm={() => {}}
        />
      ));
      expect(
        screen.getByRole('button', { name: 'Cancel' }).dataset.variant
      ).toBe('ghost');
      expect(
        screen.getByRole('button', { name: 'Confirm' }).dataset.variant
      ).toBe('danger');
    }
  );

  it('stays open while pending and can reopen after dismissal', () => {
    const [open, setOpen] = createSignal(true);
    const [pending, setPending] = createSignal(false);
    const onConfirm = vi.fn(() => setPending(true));
    render(() => (
      <ConfirmDialog
        title="Remove Member"
        body="Remove this member?"
        open={open()}
        onOpenChange={setOpen}
        pending={pending()}
        onConfirm={onConfirm}
      />
    ));

    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onConfirm).toHaveBeenCalledOnce();
    expect(open()).toBe(true);
    expect(screen.getByRole('dialog', { name: 'Remove Member' })).toBeTruthy();
    for (const name of ['Confirm', 'Cancel', 'Close confirmation']) {
      expect(
        screen.getByRole('button', { name }).hasAttribute('disabled')
      ).toBe(true);
    }

    setPending(false);
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(open()).toBe(false);
    setOpen(true);
    expect(screen.getByRole('dialog', { name: 'Remove Member' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onConfirm).toHaveBeenCalledTimes(2);
  });

  it.each([
    ['confirm', 'Confirm', 'Cancel'],
    ['cancel', 'Cancel', 'Confirm'],
  ] as const)(
    'shows the pending %s choice as busy on desktop',
    (pendingAction, busy, idle) => {
      mobile.value = false;
      const [pending, setPending] = createSignal(true);
      render(() => (
        <ConfirmDialog
          title="Archive company?"
          open
          onOpenChange={() => {}}
          pending={pending()}
          pendingAction={pendingAction}
          onConfirm={() => {}}
        />
      ));
      const button = (name: string) => screen.getByRole('button', { name });
      expect(button(busy).getAttribute('aria-busy')).toBe('true');
      expect(button(idle).hasAttribute('aria-busy')).toBe(false);
      setPending(false);
      expect(button(busy).hasAttribute('aria-busy')).toBe(false);
    }
  );
});

describe('imperative confirmation', () => {
  it.each(['confirm', 'escape'] as const)(
    'resolves a hero confirmation only after %s',
    async (action) => {
      render(() => <ImperativeDialogHost />);
      const result = confirmDialog({
        title: 'Start a call with Jacob',
        body: 'They’ll receive a notification to join.',
        mobileHero: <span>Avatars</span>,
        confirmLabel: 'Start call',
        tone: 'success',
      });
      const resolved = vi.fn();
      const resolution = (async () => resolved(await result))();
      expect(resolved).not.toHaveBeenCalled();
      expect(screen.queryByRole('button', { name: 'Cancel' })).toBeNull();
      expect(
        screen.queryByRole('button', { name: 'Close confirmation' })
      ).toBeNull();
      expect(
        screen
          .getByRole('dialog', { name: 'Start a call with Jacob' })
          .getAttribute('aria-describedby')
      ).toBeTruthy();

      if (action === 'confirm') {
        fireEvent.click(screen.getByRole('button', { name: 'Start call' }));
      } else {
        fireEvent.keyDown(document, { key: 'Escape' });
      }
      await vi.advanceTimersByTimeAsync(249);
      expect(resolved).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(1);
      await resolution;
      expect(resolved).toHaveBeenCalledExactlyOnceWith(action === 'confirm');
    }
  );

  it.each([
    ['Confirm', true],
    ['Cancel', false],
    ['Close confirmation', false],
  ] as const)(
    'resolves %s after the mobile closing animation',
    async (name, choice) => {
      render(() => <ImperativeDialogHost />);
      const result = confirmDialog({ title: 'Start call?' });
      const resolved = vi.fn();
      const resolution = (async () => resolved(await result))();

      fireEvent.click(screen.getByRole('button', { name }));
      await vi.advanceTimersByTimeAsync(249);
      expect(resolved).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(1);
      expect(await result).toBe(choice);
      await resolution;
      expect(resolved).toHaveBeenCalledOnce();
    }
  );

  it('resolves immediately on desktop', async () => {
    mobile.value = false;
    render(() => <ImperativeDialogHost />);
    const result = confirmDialog({ title: 'Start call?' });
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(await result).toBe(true);
  });

  it.each([false, true])(
    'stays open while its save runs and after one fails with mobile=%s',
    async (isMobile) => {
      mobile.value = isMobile;
      render(() => <ImperativeDialogHost />);
      const saves: ((saved: boolean) => void)[] = [];
      const save = vi.fn(
        () => new Promise<boolean>((resolve) => saves.push(resolve))
      );
      const resolved = vi.fn();
      const resolution = (async () =>
        resolved(
          await confirmDialog(
            { title: 'Archive company?', confirmLabel: 'Archive' },
            { save }
          )
        ))();
      const confirm = () => screen.getByRole('button', { name: 'Archive' });

      fireEvent.click(confirm());
      expect(confirm()).toHaveProperty('disabled', true);
      fireEvent.keyDown(document, { key: 'Escape' });
      fireEvent.click(confirm());
      await vi.advanceTimersByTimeAsync(250);
      expect(save).toHaveBeenCalledOnce();
      expect(resolved).not.toHaveBeenCalled();

      saves[0]?.(false);
      await vi.advanceTimersByTimeAsync(250);
      expect(resolved).not.toHaveBeenCalled();
      expect(confirm()).toHaveProperty('disabled', false);

      fireEvent.click(confirm());
      saves[1]?.(true);
      await vi.advanceTimersByTimeAsync(250);
      await resolution;
      expect(save).toHaveBeenCalledTimes(2);
      expect(resolved).toHaveBeenCalledExactlyOnceWith(true);
      expect(screen.queryByRole('dialog')).toBeNull();
    }
  );

  it('cancels an unfinished confirmation when its owner is disposed', async () => {
    render(() => <ImperativeDialogHost />);
    const { dispose, result } = createRoot((dispose) => ({
      dispose,
      result: confirmDialog({ title: 'Start call?' }, { owner: getOwner() }),
    }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    dispose();
    expect(await result).toBe(false);
    await vi.advanceTimersByTimeAsync(250);
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});
