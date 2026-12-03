import { cleanup, render } from '@solidjs/testing-library';
import { createStore } from 'solid-js/store';
import { afterEach, expect, it, vi } from 'vitest';
import { TaskShareInvite } from './task-share-invite';

type ShareOptions = {
  detached?: boolean;
  onOpen?: () => void;
  onClose?: () => void;
};

const { openShare, shareOptions, toastFailure, closeHoverCard, hoverCard } =
  vi.hoisted(() => ({
    openShare: vi.fn(),
    shareOptions: [] as ShareOptions[],
    toastFailure: vi.fn(),
    closeHoverCard: vi.fn(),
    hoverCard: { inside: true },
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
  useDocumentShareModal: (_target: unknown, options: ShareOptions) => {
    shareOptions.push(options);
    return openShare;
  },
}));
vi.mock('@core/component/HoverCard', () => ({
  useCloseParentHoverCard: () => closeHoverCard,
  useIsInsideHoverCard: () => hoverCard.inside,
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: toastFailure },
}));

afterEach(() => {
  cleanup();
  setFailed({ metadata: false, accessLevel: false });
  openShare.mockClear();
  toastFailure.mockClear();
  closeHoverCard.mockClear();
  shareOptions.length = 0;
  hoverCard.inside = true;
});

function renderInvite() {
  const onDone = vi.fn();
  const returnFocus = vi.fn();
  render(() => (
    <TaskShareInvite
      taskId="task-1"
      email="new@example.com"
      onDone={onDone}
      returnFocus={returnFocus}
    />
  ));
  return { onDone, returnFocus };
}

it('ends as Share opens on its own, closing the hover card it sits in', () => {
  const { onDone, returnFocus } = renderInvite();

  expect(openShare).toHaveBeenCalledOnce();
  expect(shareOptions[0]?.detached).toBe(true);
  expect(onDone).not.toHaveBeenCalled();
  expect(closeHoverCard).not.toHaveBeenCalled();

  shareOptions[0]?.onOpen?.();
  expect(onDone).toHaveBeenCalledOnce();
  expect(closeHoverCard).toHaveBeenCalledOnce();
  expect(returnFocus).not.toHaveBeenCalled();
  expect(toastFailure).not.toHaveBeenCalled();
});

it('stays with the picker outside a hover card, giving its pill focus back as Share closes', () => {
  hoverCard.inside = false;
  const { onDone, returnFocus } = renderInvite();

  expect(openShare).toHaveBeenCalledOnce();
  expect(shareOptions[0]?.detached).toBeUndefined();
  expect(shareOptions[0]?.onOpen).toBeUndefined();
  expect(returnFocus).not.toHaveBeenCalled();

  shareOptions[0]?.onClose?.();
  expect(returnFocus).toHaveBeenCalledOnce();
  expect(onDone).toHaveBeenCalledOnce();
  expect(closeHoverCard).not.toHaveBeenCalled();
});

it.each(['metadata', 'accessLevel'] as const)(
  'ends the invite when the task’s %s cannot load',
  (read) => {
    const { onDone } = renderInvite();

    setFailed(read, true);

    expect(onDone).toHaveBeenCalledOnce();
    expect(closeHoverCard).not.toHaveBeenCalled();
    expect(toastFailure).toHaveBeenCalledExactlyOnceWith(
      'Couldn’t open Share to invite new@example.com'
    );
  }
);
