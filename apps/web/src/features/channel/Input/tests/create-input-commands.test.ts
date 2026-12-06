import {
  hasAutomaticReloadHolds,
  resetReloadForNewerBuildForTests,
} from '@core/util/reloadForNewerBuild';
import { beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { createInputCommands } from '../create-input-commands';
import type { InputSnapshot } from '../types';

beforeEach(() => vi.clearAllMocks());

describe('createInputCommands', () => {
  it('does not send an empty message', async () => {
    const onSend = vi.fn();

    const commands = createInputCommands({
      view: () => ({
        mode: 'channel',
        hasPendingAttachments: false,
      }),
      snapshot: () => ({
        value: '   ',
        mentions: [],
        attachments: [],
      }),
      setIsSending: vi.fn(),
      setShowFormatRibbon: vi.fn(),
      reset: vi.fn(),
      removeTrackedAttachment: vi.fn(),
      callbacks: {
        onSend,
      },
    });

    await expect(commands.send()).resolves.toBe(false);
    expect(onSend).not.toHaveBeenCalled();
  });

  it('allows attachment-only messages', async () => {
    const onSend = vi.fn();
    const reset = vi.fn();
    const clearComposer = vi.fn();
    const snapshot: InputSnapshot = {
      value: '   ',
      mentions: [],
      attachments: [
        {
          id: 'attachment-1',
          name: 'image.png',
          kind: 'image',
        },
      ],
    };

    const commands = createInputCommands({
      view: () => ({
        mode: 'channel',
        hasPendingAttachments: false,
      }),
      snapshot: () => snapshot,
      setIsSending: vi.fn(),
      setShowFormatRibbon: vi.fn(),
      reset,
      clearComposer,
      removeTrackedAttachment: vi.fn(),
      callbacks: {
        onSend,
      },
    });

    await expect(commands.send()).resolves.toBe(true);
    expect(onSend).toHaveBeenCalledWith(snapshot);
    expect(reset).toHaveBeenCalledOnce();
    expect(clearComposer).toHaveBeenCalledOnce();
  });

  it('clears the draft before the message is delivered and restores it when send fails', async () => {
    let value = 'Hello agent';
    let duringSend = 'unset';
    const snapshot = (): InputSnapshot => ({
      value,
      mentions: [],
      attachments: [],
    });
    const commands = createInputCommands({
      view: () => ({
        mode: 'channel',
        hasPendingAttachments: false,
      }),
      snapshot,
      setIsSending: vi.fn(),
      setShowFormatRibbon: vi.fn(),
      reset: () => {
        value = '';
      },
      restoreSnapshot: (next) => {
        value = next.value;
      },
      clearComposer: vi.fn(),
      removeTrackedAttachment: vi.fn(),
      callbacks: {
        onSend: async () => {
          duringSend = value;
          throw new Error('offline');
        },
      },
    });

    await expect(commands.send()).rejects.toThrow('offline');
    expect(duringSend).toBe('');
    expect(value).toBe('Hello agent');
  });

  // The cleared message is only in this page until it is stored or back in
  // the composer, including while the surface prepares the send.
  it.each([
    { outcome: 'is delivered', delivered: true },
    { outcome: 'fails and its draft is back', delivered: false },
  ])(
    'holds automatic reloads until the message $outcome',
    async ({ delivered }) => {
      resetReloadForNewerBuildForTests();
      onTestFinished(resetReloadForNewerBuildForTests);
      let value = 'Hello';
      let heldWhileSending = false;
      let heldAtRestore = false;
      const commands = createInputCommands({
        view: () => ({ mode: 'channel', hasPendingAttachments: false }),
        snapshot: () => ({ value, mentions: [], attachments: [] }),
        setIsSending: vi.fn(),
        setShowFormatRibbon: vi.fn(),
        reset: () => {
          value = '';
        },
        restoreSnapshot: (next) => {
          heldAtRestore = hasAutomaticReloadHolds();
          value = next.value;
        },
        removeTrackedAttachment: vi.fn(),
        callbacks: {
          onSend: async () => {
            heldWhileSending = hasAutomaticReloadHolds();
            if (!delivered) throw new Error('offline');
          },
        },
      });

      const [sent] = await Promise.allSettled([commands.send()]);
      expect(sent.status).toBe(delivered ? 'fulfilled' : 'rejected');
      expect(heldWhileSending).toBe(true);
      expect(heldAtRestore).toBe(!delivered);
      expect(value).toBe(delivered ? '' : 'Hello');
      expect(hasAutomaticReloadHolds()).toBe(false);
    }
  );

  // A hold nothing releases keeps the tab on this build for good.
  it('leaves no reload hold when clearing the composer throws', async () => {
    resetReloadForNewerBuildForTests();
    onTestFinished(resetReloadForNewerBuildForTests);
    const onSend = vi.fn();
    const commands = createInputCommands({
      view: () => ({ mode: 'channel', hasPendingAttachments: false }),
      snapshot: () => ({ value: 'Hello', mentions: [], attachments: [] }),
      setIsSending: vi.fn(),
      setShowFormatRibbon: vi.fn(),
      reset: vi.fn(),
      clearComposer: () => {
        throw new Error('editor');
      },
      removeTrackedAttachment: vi.fn(),
      callbacks: { onSend },
    });

    await expect(commands.send()).rejects.toThrow('editor');
    expect(onSend).not.toHaveBeenCalled();
    expect(hasAutomaticReloadHolds()).toBe(false);
  });

  it('resets before invoking onClose', () => {
    const events: string[] = [];
    const snapshot: InputSnapshot = {
      value: 'reply',
      mentions: [],
      attachments: [],
    };

    const commands = createInputCommands({
      view: () => ({
        mode: 'reply',
        hasPendingAttachments: false,
      }),
      snapshot: () => snapshot,
      setIsSending: vi.fn(),
      setShowFormatRibbon: vi.fn(),
      reset: () => {
        events.push('reset');
      },
      removeTrackedAttachment: vi.fn(),
      callbacks: {
        onClose: () => {
          events.push('onClose');
        },
      },
    });

    commands.close();

    expect(events).toEqual(['reset', 'onClose']);
  });
});
