import {
  createListController,
  useListInteractions,
} from '@app/components/list';
import {
  TutorialRowView,
  TutorialSidebarItemView,
} from '@app/features/video-tutorials/components/TutorialEntries';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import { cleanup, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { driveListHandlesKeyEvent } from './drive-list-activation';

afterEach(() => {
  cleanup();
  setActiveScope('global');
});

const VIEWS = [
  ['tutorial row', TutorialRowView],
  ['sidebar tutorial', TutorialSidebarItemView],
] as const;

/**
 * Drive's pane over the app's hotkey engine: its file list on the pane's
 * scope, with a selected file, beside a tutorial entry.
 */
function mount(View: (typeof VIEWS)[number][1]) {
  const opened = vi.fn();
  const onOpen = vi.fn();
  const onDismiss = vi.fn();
  const pressed = vi.fn();
  function Pane() {
    useHotKeyRoot();
    const [attachPane, paneScope] = useHotkeyDOMScope('drive');
    const list = createListController({
      items: () => [{ id: 'selected-file' }],
      getKey: (item) => item.id,
      onActivate: (activation) => opened(activation.key),
    });
    list.focus.set('selected-file');
    useListInteractions({
      controller: list,
      scopeId: paneScope,
      scrollHandle: () => undefined,
      activation: { shouldHandleKeyEvent: driveListHandlesKeyEvent },
    });
    return (
      <div ref={(element) => attachGlobalDOMScope(element)}>
        <div ref={attachPane}>
          <View
            title="Learn how to use Macro Docs"
            snippet="Write together"
            length="1:15"
            onOpen={onOpen}
            onDismiss={onDismiss}
          />
          <button type="button" onClick={() => pressed('Recent')}>
            Recent
          </button>
          <div role="grid" aria-label="Drive files" tabIndex={0}>
            <button
              type="button"
              role="checkbox"
              aria-checked="true"
              aria-label="Select file"
              onClick={() => pressed('Select file')}
            />
          </div>
        </div>
      </div>
    );
  }
  render(() => <Pane />);
  return { opened, onOpen, onDismiss, pressed };
}

describe.each(VIEWS)('Enter in Drive beside a %s', (_, View) => {
  it('opens the selected file from the list', async () => {
    const user = userEvent.setup();
    const { opened, onOpen } = mount(View);
    screen.getByRole('grid', { name: 'Drive files' }).focus();

    await user.keyboard('{Enter}');
    expect(opened).toHaveBeenCalledWith('selected-file');
    expect(onOpen).not.toHaveBeenCalled();
  });

  it('plays the tutorial instead of opening the selected file', async () => {
    const user = userEvent.setup();
    const { opened, onOpen } = mount(View);
    screen.getByRole('button', { name: /Learn how to use Macro Docs/ }).focus();

    await user.keyboard('{Enter}');
    expect(onOpen).toHaveBeenCalledOnce();
    expect(opened).not.toHaveBeenCalled();
  });

  it('dismisses the tutorial instead of opening the selected file', async () => {
    const user = userEvent.setup();
    const { opened, onDismiss } = mount(View);
    screen.getByRole('button', { name: 'Dismiss' }).focus();

    await user.keyboard('{Enter}');
    expect(onDismiss).toHaveBeenCalledOnce();
    expect(opened).not.toHaveBeenCalled();
  });

  it.each([
    ['a sidebar tab', 'button', 'Recent'],
    ['a row checkbox a click left focused', 'checkbox', 'Select file'],
  ] as const)('leaves Enter on %s to the list', async (_, role, name) => {
    const user = userEvent.setup();
    const { opened, pressed } = mount(View);
    screen.getByRole(role, { name }).focus();

    await user.keyboard('{Enter}');
    expect(opened).toHaveBeenCalledWith('selected-file');
    expect(pressed).not.toHaveBeenCalled();
  });
});
