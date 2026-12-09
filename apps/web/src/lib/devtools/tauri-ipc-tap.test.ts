import { beforeEach, describe, expect, it, vi } from 'vitest';
import type * as Registry from './registry';
import type * as Tap from './tauri-ipc-tap';

// The registry is module state. Each test loads a fresh copy of it and of
// the tap that reports to it.
let registry: typeof Registry;
let tap: typeof Tap;

beforeEach(async () => {
  localStorage.clear();
  vi.resetModules();
  registry = await import('./registry');
  tap = await import('./tauri-ipc-tap');
  registry.setDevtoolsActive(true);
});

const reported = () => registry.createLocalClient().events(tap.NATIVE_SOURCE);

describe('tapInvoke', () => {
  it('passes a resolved call through and reports it once', async () => {
    const answer = { build: 412 };
    const invoke = tap.tapInvoke(async <Answer>() => answer as Answer);

    await expect(invoke('get_bundle_debug_info')).resolves.toBe(answer);

    const events = await reported();
    expect(events).toHaveLength(1);
    expect(events[0]).toMatchObject({
      name: 'invoke',
      level: 'info',
      data: {
        cmd: 'get_bundle_debug_info',
        ok: true,
        error: null,
        argKeys: [],
        argBytes: 0,
      },
    });
  });

  it('passes a rejection through unchanged and reports it once as an error', async () => {
    const failure = 'Command get_macos_notification_permission not found';
    const invoke = tap.tapInvoke(() => Promise.reject(failure));

    await expect(invoke('get_macos_notification_permission')).rejects.toBe(
      failure
    );

    const events = await reported();
    expect(events).toHaveLength(1);
    expect(events[0]).toMatchObject({
      level: 'error',
      data: { ok: false, error: 'command not found' },
    });
  });

  it('hands the command, arguments and options to invoke as given', async () => {
    const calls: unknown[][] = [];
    const invoke = tap.tapInvoke(async <Answer>(...call: unknown[]) => {
      calls.push(call);
      return undefined as Answer;
    });
    const args = { path: '/tmp/a' };
    const options = { headers: { 'x-kind': 'test' } };

    await invoke('read_file', args, options);
    await invoke('ping');

    expect(calls).toEqual([['read_file', args, options], ['ping']]);
    expect(calls[0][1]).toBe(args);
  });

  it('reports the argument names and size, never a value', async () => {
    const invoke = tap.tapInvoke(async <Answer>() => undefined as Answer);

    await invoke('save_note', {
      title: 'Quarterly plan é',
      body: new Uint8Array(1000),
    });

    const [event] = await reported();
    expect(event.data).toMatchObject({
      argKeys: ['title', 'body'],
      // `{"title":"Quarterly plan é"}` is 29 bytes of UTF-8, plus the body.
      argBytes: 1029,
    });
    expect(JSON.stringify(event)).not.toContain('Quarterly');
  });

  it('reports the size of a binary body', async () => {
    const invoke = tap.tapInvoke(async <Answer>() => undefined as Answer);

    await invoke('upload', new Uint8Array(2048));
    await invoke('upload', [1, 2, 3]);

    const events = await reported();
    expect(events.map((event) => event.data)).toMatchObject([
      { argKeys: [], argBytes: 2048 },
      { argKeys: [], argBytes: 3 },
    ]);
  });

  it('keeps the message of a failed command out of the event', async () => {
    const invoke = tap.tapInvoke(() =>
      Promise.reject('no such file: /Users/ada/secret.txt')
    );

    await expect(invoke('read_file')).rejects.toBe(
      'no such file: /Users/ada/secret.txt'
    );

    const [event] = await reported();
    expect(event.data).toMatchObject({ error: 'rejected' });
    expect(JSON.stringify(event)).not.toContain('secret');
  });

  it('still makes the call when the arguments have no JSON form', async () => {
    const invoke = tap.tapInvoke(async <Answer>() => 'sent' as Answer);
    const args: Record<string, unknown> = {};
    args.self = args;

    await expect(invoke('loop', args)).resolves.toBe('sent');

    const [event] = await reported();
    expect(event.data).toMatchObject({ argKeys: ['self'], argBytes: null });
  });

  it('passes a rejection through when the arguments have no JSON form', async () => {
    const failure = new Error('native side gone');
    const invoke = tap.tapInvoke(() => Promise.reject(failure));
    const args: Record<string, unknown> = {};
    args.self = args;

    await expect(invoke('loop', args)).rejects.toBe(failure);

    const [event] = await reported();
    expect(event.data).toMatchObject({ ok: false, error: 'Error' });
  });

  it('reports nothing while devtools is off', async () => {
    registry.setDevtoolsActive(false);
    const invoke = tap.tapInvoke(async <Answer>() => 'answer' as Answer);
    let measured = false;
    const args = {
      toJSON() {
        measured = true;
        return {};
      },
    };

    await expect(invoke('ping', args)).resolves.toBe('answer');

    expect(await reported()).toEqual([]);
    // Off also means no work: the arguments are not even measured.
    expect(measured).toBe(false);
  });
});

describe('invoke from lib/tauri/invoke', () => {
  it('reports a call although Tauri defines its own invoke read-only', async () => {
    // As Tauri's startup script defines them: a value and nothing else, so
    // neither the object nor its `invoke` can be replaced. That also holds
    // for the rest of this file.
    const internals = Object.defineProperty({}, 'invoke', {
      value: async (cmd: string) => `answer to ${cmd}`,
    });
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: internals });
    const { invoke } = await import('../tauri/invoke');

    await expect(invoke('get_native_build_time')).resolves.toBe(
      'answer to get_native_build_time'
    );

    const events = await reported();
    expect(events.map((event) => event.data)).toMatchObject([
      { cmd: 'get_native_build_time', ok: true },
    ]);
  });
});
