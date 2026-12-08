import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { ErrorBoundary, type JSX } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { message } from '../../email-message/tests/messages';
import { createComposeContext } from '../tests/capabilities';
import { ReplyInputView } from './reply-input';

const capture = vi.hoisted(() => vi.fn());
// Stop at the controller boundary: this suite verifies which restored content
// the view supplies, without mounting app-owned editor plugins and toolbars.
vi.mock('../primitives/reply-composer', () => ({
  createReplyComposer: (options: unknown) => {
    capture(options);
    throw new Error('Controller boundary reached');
  },
}));
vi.mock('@ui', () => ({
  cn: (...classes: unknown[]) => classes.filter(Boolean).join(' '),
  Button: (props: JSX.ButtonHTMLAttributes<HTMLButtonElement>) => (
    <button {...props} />
  ),
}));
vi.mock(
  '@core/component/LexicalMarkdown/builder/MarkdownConfigBuilder',
  () => ({})
);
vi.mock('@core/component/LexicalMarkdown/builder/MarkdownShell', () => ({}));
vi.mock('@components/app/split-layout/split-router/mention-links', () => ({}));
vi.mock('@core/hotkey/hotkeys', () => ({}));
vi.mock('../components/attachment-viewer', () => ({}));
vi.mock('./reply-envelope', () => ({}));

afterEach(() => {
  cleanup();
  capture.mockClear();
});

function renderReply(context: ReturnType<typeof createComposeContext>) {
  render(() => (
    <ErrorBoundary fallback={<div>Controller captured</div>}>
      <ReplyInputView
        context={context}
        draft={message('draft', { is_draft: true })}
        preloadedHtml="<p>Seed quote</p>"
        sourceEntityId="thread"
        replyingTo={() => message('parent')}
        session={{
          thread: () => undefined,
          recipientOptions: () => [],
          ownsThreadInbox: () => true,
          isPersonalReply: () => false,
          onDraftRemoved() {},
          exitToThread: () => false,
          replyRequest: { replyType: () => undefined, clear() {} },
        }}
      />
    </ErrorBoundary>
  ));
}
it.each([
  { body: '', expected: '' },
  { body: '', text: 'Stale plain text', expected: '' },
  {
    body: undefined,
    text: 'Plain & simple',
    expected:
      '<div><span style="white-space: pre-wrap;">Plain &amp; simple</span></div>',
  },
  { body: undefined, expected: '' },
  { body: null, expected: '' },
  { body: btoa('<p>Saved reply</p>'), expected: '<p>Saved reply</p>' },
  { body: '', committed: true, expected: '' },
  { body: undefined, missing: true, expected: '<p>Seed quote</p>' },
])(
  'restores reply HTML and saved ID ($body, committed=$committed, missing=$missing)',
  async ({ body, text, committed, missing, expected }) => {
    const context = createComposeContext();
    context.drafts.readDraft = async () =>
      missing
        ? undefined
        : {
            draft: message('draft', {
              is_draft: true,
              body_html_sanitized: body,
              body_text: text,
            }),
            persistence: committed ? 'committed' : 'queued',
          };
    renderReply(context);
    await waitFor(() =>
      expect(capture).toHaveBeenCalledWith(
        expect.objectContaining({ preloadedHtml: expected })
      )
    );
    expect(capture.mock.calls[0][0].initialSavedDraftId).toBe(
      committed || missing ? 'draft' : undefined
    );
    // A saved reply that loads with its thread leaves the keyboard alone.
    expect(capture.mock.calls[0][0].retriedLoad).toBe(false);
  }
);

it('lets a reply take the keyboard once a draft load the user retried succeeds', async () => {
  const context = createComposeContext();
  let attempts = 0;
  context.drafts.readDraft = async () => {
    attempts += 1;
    if (attempts === 1) throw new Error('cache worker timeout: read');
    return {
      draft: message('draft', { is_draft: true }),
      persistence: 'committed',
    };
  };
  renderReply(context);

  const retry = await screen.findByRole('button', { name: 'Retry' });
  retry.focus();
  fireEvent.click(retry);

  await waitFor(() =>
    expect(capture).toHaveBeenCalledWith(
      expect.objectContaining({ retriedLoad: true })
    )
  );
});

vi.mock('@app/features/email-message/components/attachment-pill', () => ({}));
vi.mock('@core/component/FileDropOverlay', () => ({}));
vi.mock(
  '@core/component/LexicalMarkdown/plugins/ios-cursor-scroll',
  () => ({})
);
vi.mock('@core/directive/fileFolderDrop', () => ({}));
vi.mock('@core/directive/fileSelector', () => ({}));
vi.mock('@core/hotkey/tokens', () => ({}));
vi.mock('@core/mobile/useTouchOutsideToDismissKeyboard', () => ({}));
vi.mock('../components/draft-sync-status', () => ({}));
vi.mock('../components/email-date-selector', () => ({}));
vi.mock('../components/email-schedule-summary', () => ({}));
vi.mock('../components/macro-signature-button', () => ({}));
vi.mock('../components/mobile-reply-toolbar', () => ({}));
vi.mock('../components/signature-preview', () => ({}));
vi.mock('../primitives/prepare-email-body', () => ({}));
