import { fireEvent, render } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DatabaseDraftTitle } from './DatabaseDraftTitle';

/** Renders the draft title with a rename that lands or fails as told. */
function draft(lands: (name: string) => boolean | Promise<boolean>) {
  const renames: string[] = [];
  const view = render(() => (
    <DatabaseDraftTitle
      onRename={async (name) => {
        renames.push(name);
        return await lands(name);
      }}
      onExit={() => undefined}
      canTakeFocus={() => true}
    />
  ));
  const input = view.getByRole('textbox', { name: 'Database name' });
  const type = async (value: string) => {
    fireEvent.input(input, { target: { value } });
    await vi.advanceTimersByTimeAsync(400);
  };
  const enter = async () => {
    fireEvent.keyDown(input, { key: 'Enter' });
    await vi.advanceTimersByTimeAsync(0);
  };
  return { renames, type, enter };
}

describe('the draft database title', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('sends nothing for an untouched title', async () => {
    const { renames, enter } = draft(() => true);
    await enter();
    expect(renames).toEqual([]);
  });

  it('retries a cleared name on Enter when its save failed', async () => {
    let online = true;
    const { renames, type, enter } = draft(() => online);
    await type('Roadmap');
    online = false;
    await type('');
    online = true;
    await enter();
    expect(renames).toEqual([
      'Roadmap',
      'Untitled database',
      'Untitled database',
    ]);
  });

  it('retries a cleared name whose save fails after Enter', async () => {
    let fail: (landed: boolean) => void = () => undefined;
    let first = true;
    const { renames, type, enter } = draft((name) => {
      if (name !== 'Untitled database' || !first) return true;
      first = false;
      return new Promise<boolean>((resolve) => {
        fail = resolve;
      });
    });
    await type('Roadmap');
    await type('');
    // Enter while the reset is still on its way; it then fails.
    await enter();
    fail(false);
    await vi.advanceTimersByTimeAsync(0);
    expect(renames).toEqual([
      'Roadmap',
      'Untitled database',
      'Untitled database',
    ]);
  });

  it('does not send a cleared name again once it landed', async () => {
    const { renames, type, enter } = draft(() => true);
    await type('Roadmap');
    await type('');
    await enter();
    // A rename made elsewhere since then stays.
    expect(renames).toEqual(['Roadmap', 'Untitled database']);
  });
});
