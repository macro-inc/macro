import { cleanup, render } from '@solidjs/testing-library';
import { createStore } from 'solid-js/store';
import { afterEach, expect, it, vi } from 'vitest';
import { TaskShareInvite } from './task-share-invite';

const { openShare, shareOptions, toastFailure } = vi.hoisted(() => ({
  openShare: vi.fn(),
  shareOptions: [] as { onClose?: () => void }[],
  toastFailure: vi.fn(),
}));

const [failed, setFailed] = createStore({
  metadata: false,
  accessLevel: false,
});

vi.mock('@queries/storage/document-metadata', () => ({
  useDocumentMetadataQuery: () => ({
    get isLoadingError() {
      return failed.metadata;
    },
  }),
  useDocumentAccessLevelQuery: () => ({
    get isLoadingError() {
      return failed.accessLevel;
    },
  }),
}));
vi.mock('@core/component/TopBar/shareModal', () => ({
  useDocumentShareModal: (
    _target: unknown,
    options: { onClose?: () => void }
  ) => {
    shareOptions.push(options);
    return openShare;
  },
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: toastFailure },
}));

afterEach(() => {
  cleanup();
  setFailed({ metadata: false, accessLevel: false });
  openShare.mockClear();
  toastFailure.mockClear();
  shareOptions.length = 0;
});

it('opens Share and reports when it closes', () => {
  const onClose = vi.fn();
  render(() => (
    <TaskShareInvite
      taskId="task-1"
      email="new@example.com"
      onClose={onClose}
    />
  ));

  expect(openShare).toHaveBeenCalledOnce();
  expect(onClose).not.toHaveBeenCalled();
  shareOptions[0]?.onClose?.();
  expect(onClose).toHaveBeenCalledOnce();
  expect(toastFailure).not.toHaveBeenCalled();
});

it.each(['metadata', 'accessLevel'] as const)(
  'ends the invite when the task’s %s cannot load',
  (read) => {
    const onClose = vi.fn();
    render(() => (
      <TaskShareInvite
        taskId="task-1"
        email="new@example.com"
        onClose={onClose}
      />
    ));

    setFailed(read, true);

    expect(onClose).toHaveBeenCalledOnce();
    expect(toastFailure).toHaveBeenCalledExactlyOnceWith(
      'Couldn’t open Share to invite new@example.com'
    );
  }
);
