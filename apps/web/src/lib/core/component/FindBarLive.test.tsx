import { fireEvent, render } from '@solidjs/testing-library';
import { Show } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createLiveFindBarController } from './createFindBarController';
import { FindBar } from './FindBar';
import { FindBarMatchCount } from './FindBarLive';

const WORDS = ['apple', 'apricot', 'banana', 'avocado'];

function mountBar() {
  const navigate = vi.fn();
  const list = document.createElement('div');
  list.tabIndex = -1;
  document.body.append(list);
  let controller!: ReturnType<typeof createLiveFindBarController<string>>;
  const result = render(() => {
    controller = createLiveFindBarController<string>(
      ({ query }) => ({
        results: () =>
          query() ? WORDS.filter((word) => word.startsWith(query())) : [],
        keyOf: (word) => word,
        isFetching: () => false,
        navigate,
      }),
      { focusOnClose: () => list.focus() }
    );
    return (
      <Show when={controller.isOpen()}>
        <FindBar controller={controller}>
          <FindBar.Input />
          <FindBarMatchCount />
        </FindBar>
      </Show>
    );
  });
  return { result, navigate, list, controller: () => controller };
}

afterEach(() => {
  document.body.innerHTML = '';
});

describe('a find-as-you-type bar', () => {
  it('counts as you type, steps on Enter and Shift+Enter, and gives Escape’s focus back to the list', async () => {
    const { result, navigate, list, controller } = mountBar();
    controller().open();
    const input = await result.findByRole('textbox');
    expect(document.activeElement).toBe(input);

    fireEvent.input(input, { target: { value: 'a' } });
    expect(result.container.textContent).toContain('3');
    expect(navigate).not.toHaveBeenCalled();

    fireEvent.keyDown(input, { key: 'Enter' });
    expect(navigate).toHaveBeenLastCalledWith('apple');
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(navigate).toHaveBeenLastCalledWith('apricot');
    expect(result.container.textContent).toContain('2 of 3');
    fireEvent.keyDown(input, { key: 'Enter', shiftKey: true });
    expect(navigate).toHaveBeenLastCalledWith('apple');

    fireEvent.keyDown(input, { key: 'Escape' });
    expect(controller().isOpen()).toBe(false);
    expect(result.queryByRole('textbox')).toBeNull();
    expect(document.activeElement).toBe(list);

    // Opening again keeps the text, selected, so typing replaces it.
    controller().open();
    const reopened = (await result.findByRole('textbox')) as HTMLInputElement;
    await Promise.resolve();
    expect(reopened.value).toBe('a');
    expect(document.activeElement).toBe(reopened);
    expect([reopened.selectionStart, reopened.selectionEnd]).toEqual([0, 1]);
  });
});
