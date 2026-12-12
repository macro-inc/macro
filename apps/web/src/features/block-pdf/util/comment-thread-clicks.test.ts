import { afterEach, describe, expect, it } from 'vitest';
import { skipCommentThreadClicks } from './comment-thread-clicks';

function setup() {
  const viewerRoot = document.createElement('div');
  const page = document.createElement('div');
  const pageText = document.createElement('span');
  const overlay = document.createElement('div');
  const card = document.createElement('div');
  card.dataset.commentThread = 'draft-thread';
  const send = document.createElement('button');
  card.append(send);
  const badge = document.createElement('div');
  badge.dataset.commentBadge = 'draft-thread';
  const badgeIcon = document.createElement('span');
  badge.append(badgeIcon);
  overlay.append(card, badge);
  page.append(pageText, overlay);
  viewerRoot.append(page);
  document.body.append(viewerRoot);

  const state = {
    draft: true,
    draftWhenSent: null as boolean | null,
    pageClicks: 0,
    viewerClicks: 0,
  };
  const discardDraft = skipCommentThreadClicks(() => {
    state.draft = false;
  });
  page.addEventListener('click', (event) => {
    discardDraft(event);
    state.pageClicks += 1;
  });
  viewerRoot.addEventListener('click', (event) => {
    discardDraft(event);
    state.viewerClicks += 1;
  });
  // Solid delegates onClick to the document, so the card's Send handler runs
  // after the page's and the viewer's native listeners have seen the click.
  const sendHandler = (event: MouseEvent) => {
    if (event.target === send) state.draftWhenSent = state.draft;
  };
  document.addEventListener('click', sendHandler);

  return {
    pageText,
    send,
    badgeIcon,
    state,
    dispose: () => {
      document.removeEventListener('click', sendHandler);
      viewerRoot.remove();
    },
  };
}

describe('skipCommentThreadClicks', () => {
  let dispose = () => {};
  afterEach(() => dispose());

  it('keeps a new comment draft for the Send button clicked in its card', () => {
    const view = setup();
    dispose = view.dispose;

    view.send.click();

    expect(view.state.draftWhenSent).toBe(true);
    expect(view.state.draft).toBe(true);
  });

  it('keeps the thread when its badge is clicked to open the card', () => {
    const view = setup();
    dispose = view.dispose;

    view.badgeIcon.click();

    expect(view.state.draft).toBe(true);
  });

  it('skips only the reset, not the rest of the listener', () => {
    const view = setup();
    dispose = view.dispose;

    view.send.click();

    expect(view.state).toMatchObject({ pageClicks: 1, viewerClicks: 1 });
  });

  it('still handles a click on the page itself', () => {
    const view = setup();
    dispose = view.dispose;

    view.pageText.click();

    expect(view.state.draft).toBe(false);
  });
});
