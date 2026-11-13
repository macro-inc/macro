import { fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import { err, ok } from 'neverthrow';
import { createSignal, Show } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { TranslationButton } from '../components/translation-button';
import type { TranslateSegments, TranslationTarget } from '../core/translation';
import { createTranslation } from './create-translation';

vi.mock('@app/observability/ui-operation', () => ({
  startUiOperation: () => ({
    run: (work: () => unknown) => work(),
    span: { error: vi.fn() },
    finish: vi.fn(),
    afterPaint: vi.fn(),
    cancel: vi.fn(),
  }),
}));

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

describe('message translation', () => {
  it('loads, translates, restores, and reuses a successful result', async () => {
    const request = deferred<Awaited<ReturnType<TranslateSegments>>>();
    const translate = vi.fn<TranslateSegments>(() => request.promise);
    const applied: string[][] = [];
    const restore = vi.fn();
    render(() => {
      const translation = createTranslation({
        target: () => ({
          segments: ['Bonjour'],
          apply: (values) =>
            applied.push(values.filter((v): v is string => v !== undefined)),
          restore,
        }),
        language: () => 'en',
        scope: () => 'viewer:1',
        translate,
        detectLanguage: async () => false,
        onError: vi.fn(),
        surface: 'channel',
      });
      return (
        <TranslationButton
          pending={translation.pending()}
          translated={translation.translated()}
          surface="channel"
          onClick={async () => {
            await translation.toggle();
          }}
        />
      );
    });
    const button = screen.getByRole('button', { name: 'Translate' });
    fireEvent.click(button);
    expect(button.hasAttribute('disabled')).toBe(true);
    expect(button.getAttribute('aria-busy')).toBe('true');
    request.resolve(ok(['Hello']));
    await waitFor(() =>
      expect(button.getAttribute('aria-label')).toBe('Show original')
    );
    expect(applied).toEqual([['Hello']]);
    expect(button.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(button);
    expect(restore).toHaveBeenCalledOnce();
    expect(button.getAttribute('aria-label')).toBe('Translate');
    fireEvent.click(button);
    expect(translate).toHaveBeenCalledOnce();
    expect(applied).toEqual([['Hello'], ['Hello']]);
  });

  it('restores partial batches on failure and reports the error', async () => {
    const applied = vi.fn();
    const restore = vi.fn();
    const onError = vi.fn();
    const translate = vi
      .fn<TranslateSegments>()
      .mockResolvedValueOnce(ok(Array(64).fill('Hello')))
      .mockResolvedValueOnce(err({ kind: 'request' }));
    let toggle!: () => Promise<void>;
    render(() => {
      const translation = createTranslation({
        target: () => ({
          segments: Array(65).fill('Bonjour'),
          apply: applied,
          restore,
        }),
        language: () => 'en',
        scope: () => 'viewer:1',
        translate,
        detectLanguage: async () => false,
        onError,
        surface: 'email',
      });
      toggle = translation.toggle;
      return <span />;
    });
    await toggle();
    expect(applied).toHaveBeenCalledOnce();
    expect(restore).toHaveBeenCalledOnce();
    expect(onError).toHaveBeenCalledWith({ kind: 'request' });
  });

  it.each(['content', 'locale', 'account'] as const)(
    'drops a late response after %s replacement',
    async (changed) => {
      const request = deferred<Awaited<ReturnType<TranslateSegments>>>();
      const apply = vi.fn();
      const restore = vi.fn();
      const original: TranslationTarget = {
        segments: ['Bonjour'],
        apply,
        restore,
      };
      let replace!: () => void;
      let toggle!: () => Promise<void>;
      let requestSignal: AbortSignal | undefined;
      render(() => {
        const [target, setTarget] = createSignal(original);
        const [language, setLanguage] = createSignal('en');
        const [scope, setScope] = createSignal('viewer:1');
        const translation = createTranslation({
          target,
          language,
          scope,
          translate: (_segments, _language, signal) => {
            requestSignal = signal;
            return request.promise;
          },
          detectLanguage: async () => false,
          onError: vi.fn(),
          surface: 'email',
        });
        replace = {
          content: () =>
            setTarget({
              segments: ['Salut'],
              apply: vi.fn(),
              restore: vi.fn(),
            }),
          locale: () => setLanguage('de'),
          account: () => setScope('viewer:2'),
        }[changed];
        toggle = translation.toggle;
        return <span>{translation.pending().toString()}</span>;
      });
      const pending = toggle();
      replace();
      request.resolve(ok(['Hello']));
      await pending;
      expect(requestSignal?.aborted).toBe(true);
      expect(apply).not.toHaveBeenCalled();
      expect(restore).toHaveBeenCalledOnce();
    }
  );

  it('waits for a language mismatch and keeps restoration available after translating', async () => {
    const detection = deferred<boolean | undefined>();
    const request = deferred<Awaited<ReturnType<TranslateSegments>>>();
    render(() => {
      const translation = createTranslation({
        target: () => ({
          segments: ['Hello world'],
          apply: vi.fn(),
          restore: vi.fn(),
        }),
        language: () => 'en',
        scope: () => 'viewer:1',
        translate: () => request.promise,
        detectLanguage: () => detection.promise,
        onError: vi.fn(),
        surface: 'channel',
      });
      return (
        <Show when={translation.visible()}>
          <TranslationButton
            pending={translation.pending()}
            translated={translation.translated()}
            surface="channel"
            onClick={async () => {
              await translation.toggle();
            }}
          />
        </Show>
      );
    });
    expect(screen.queryByRole('button', { name: 'Translate' })).toBeNull();
    detection.resolve(false);
    fireEvent.click(await screen.findByRole('button', { name: 'Translate' }));
    await waitFor(() =>
      expect(
        screen
          .getByRole('button', { name: 'Translate' })
          .hasAttribute('disabled')
      ).toBe(true)
    );
    request.resolve(ok(['Hello world']));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Show original' })).toBeTruthy()
    );
    fireEvent.click(screen.getByRole('button', { name: 'Show original' }));
    expect(screen.getByRole('button', { name: 'Translate' })).toBeTruthy();
  });

  it.each([true, undefined])('hides detection result %s', async (result) => {
    const detection = deferred<boolean | undefined>();
    render(() => {
      const translation = createTranslation({
        target: () => ({
          segments: ['Hello world'],
          apply: vi.fn(),
          restore: vi.fn(),
        }),
        language: () => 'en',
        scope: () => 'viewer:1',
        translate: async () => ok([]),
        detectLanguage: () => detection.promise,
        onError: vi.fn(),
        surface: 'channel',
      });
      return (
        <Show when={translation.visible()}>
          <span>Available</span>
        </Show>
      );
    });
    detection.resolve(result);
    await detection.promise;
    expect(screen.queryByText('Available')).toBeNull();
  });
});
