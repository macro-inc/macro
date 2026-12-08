import '@app/index.css';
import type {
  EmailComposeContext,
  SaveEmailDraft,
} from '@app/features/email-compose/context/compose-capabilities';
import { EmailFormContextProvider } from '@app/features/email-compose/context/email-form-context';
import { decodeBase64Utf8 } from '@app/features/email-compose/core/decode-base64';
import { message } from '@app/features/email-message/tests/messages';
import { DraftReplyButton } from '@app/features/email-thread/components/draft-reply-button';
import { EmailThreadStateProvider } from '@app/features/email-thread/context/email-thread-state-context';
import type {
  DraftReplyState,
  EmailThreadDraftReply,
} from '@app/features/email-thread/context/email-thread-view-context';
import { EmailThreadViewProvider } from '@app/features/email-thread/context/email-thread-view-context';
import { createEmailThreadState } from '@app/features/email-thread/primitives/email-thread-state';
import {
  createThreadContext,
  thread,
} from '@app/features/email-thread/tests/fixtures';
import { ThreadReplyInput } from '@app/features/email-thread/views/thread-reply-input';
import { DraftOriginBar } from '@app/features/suggestions/components/draft-origin-bar';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { initializeLexical } from '@core/component/LexicalMarkdown/init';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessProvider } from '@core/context/quickAccess/QuickAccessProvider';
import { UserContextProvider } from '@core/context/user';
import { useHotKeyRoot } from '@core/hotkey/hotkeys';
import { EntityProvider } from '@entity';
import { staticChannelDirectory } from '@queries/channel/directory';
import { Route, Router } from '@solidjs/router';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, onMount, Show } from 'solid-js';
import { render } from 'solid-js/web';

const encode = (html: string) =>
  btoa(String.fromCharCode(...new TextEncoder().encode(html)));

const embedded = new URLSearchParams(location.search).has('embedded');
const embeddedHtml = `<p><a data-document-mention="true" data-document-id="attached-document" data-document-name="attachment.pdf" data-block-name="pdf" href="/app/pdf/attached-document">attachment.pdf</a></p>
<p><img src="/tests/functional/email-draft-reply/picture.svg" data-src-type="url" data-image-id="inline-picture" alt="Inline picture" width="48" height="48"></p>
<p><video src="/tests/functional/email-draft-reply/clip.webm" data-src-type="url" data-video-id="inline-video" width="48" height="48"></video></p>`;

const parent = message('parent', {
  from: { email: 'sender@example.com' },
  to: [{ email: 'me@example.com' }],
});
const original = message('draft', {
  from: { email: 'me@example.com' },
  to: [{ email: 'sender@example.com' }],
  is_draft: true,
  replying_to_id: 'parent',
  internal_date_ts: undefined,
  subject: 'Re: Subject',
  body_text: 'Original reply',
  body_html_sanitized: encode(
    `<p>Original reply</p>${embedded ? embeddedHtml : ''}`
  ),
  draft_generation: 0,
  updated_at: '2026-12-04T04:34:00Z',
});
// What an agent's EmailDraft.update writes: a text body only.
const rewritten = {
  ...original,
  body_text: 'Rewritten reply',
  body_html_sanitized: null,
  body_macro: null,
  updated_at: '2026-12-04T04:35:32Z',
};

const [server, setServer] = createSignal(original);
// The draft as the open thread last read it.
const [threadDraft, setThreadDraft] = createSignal(original);
const [present, setPresent] = createSignal(true);
const [saved, setSaved] = createSignal<SaveEmailDraft[]>([]);
const readServer = () =>
  new Promise<void>((resolve) =>
    setTimeout(() => {
      setThreadDraft(server());
      resolve();
    }, 50)
  );

const [ask, setAsk] = createSignal<DraftReplyState>({ phase: 'closed' });
const [writing, setWriting] = createSignal(false);
const [instruction, setInstruction] = createSignal('');
const [currentText, setCurrentText] = createSignal('');
let complete: (text: string | undefined) => void = () => {};
let finishUpload: () => void = () => {};
const draftReply: EmailThreadDraftReply = {
  available: () => true,
  writing,
  offline: () => false,
  state: ask,
  saved: () => [],
  draft: () => setAsk({ phase: 'editing', instruction: '' }),
  cancel: () => setAsk({ phase: 'closed' }),
  submit: (text) => {
    setInstruction(text);
    setAsk({ phase: 'writing', instruction: text });
    setWriting(true);
    complete = (answer) => {
      setWriting(false);
      setAsk(
        answer === undefined
          ? { phase: 'error', instruction: text }
          : { phase: 'closed' }
      );
    };
  },
  rewrite: (instruction, text) => {
    setInstruction(instruction);
    setCurrentText(text);
    setWriting(true);
    return new Promise((resolve) => {
      complete = (answer) => {
        setWriting(false);
        resolve(answer);
      };
    });
  },
};
const mobile = new URLSearchParams(location.search).has('mobile');

const context: EmailComposeContext = {
  createRecipientSource: undefined,
  drafts: {
    readDraft: async () => ({
      draft: threadDraft(),
      persistence: 'committed',
    }),
    saveDraft: async (input) => {
      setSaved((previous) => [...previous, input]);
      return { draftId: 'draft', threadId: 'thread', inboxId: 'inbox' };
    },
    transferDraft: async () => ({
      draftId: 'transferred-draft',
      threadId: 'transferred-thread',
      attachments: [],
    }),
    deleteDraft: async () => {},
    restoreDraft: async () => {},
  },
  attachmentStorage: {
    uploadAttachments: async () => {},
    completeAttachment: async () => {},
    addForwardedAttachments: async () => {},
    removeAttachment: async () => {},
    removeForwardedAttachment: async () => {},
  },
  delivery: {
    sendMessage: async () => ({ inboxId: 'inbox' }),
    unschedule: async () => {},
    schedule: async () => {},
    archive: async () => {},
    undoSend: async () => {},
  },
  draftLifecycle: {
    observe: () => ({
      state: () => undefined,
      refresh: async () => undefined,
    }),
  },
  notices: {
    feedback: {
      success: () => undefined,
      failure: () => undefined,
      alert: () => undefined,
      loading: () => undefined,
      dismiss: () => {},
    },
    blockingNotice: async () => {},
    confirm: async () => true,
    reportError: () => {},
  },
  accounts: {
    inboxes: () => [
      { id: 'inbox', email_address: 'me@example.com', settings: {} },
    ],
    loading: () => false,
    failed: () => false,
    primaryId: () => 'inbox',
  },
  connectivity: { looksOffline: () => false },
  presentation: {
    viewerLoading: () => false,
    onUpgrade: () => {},
    prepareSignatureLinks: () => {},
    isTouch: () => mobile,
    isMobile: () => mobile,
    scheduleEnabled: false,
  },
  editorFiles: {
    readDroppedFiles: () => {},
    makePublic: () => {},
    uploadEditorFiles: () => {},
    uploadDocuments: () =>
      new Promise((resolve) => {
        finishUpload = () =>
          resolve([
            {
              documentId: 'uploaded-document',
              name: 'large.pdf',
              blockName: 'pdf',
            },
          ]);
      }),
  },
  viewerEmail: () => 'me@example.com',
  recipients: () => [],
  recipientName: (id) => id,
  hasPaidAccess: () => true,
  recordMention: () => {},
};

/** The thread's reply card for a saved draft, as the thread view mounts it. */
function Thread() {
  const threadContext = {
    ...createThreadContext({
      thread: () => thread([parent, threadDraft()]),
      refresh: readServer,
    }),
    present,
  };
  const state = createEmailThreadState(threadContext);
  // An opened thread shows its cached copy, then the read that revalidates it.
  onMount(() => setTimeout(() => setThreadDraft(server()), 50));
  return (
    <EmailThreadViewProvider
      value={{
        thread: threadContext,
        compose: context,
        draftReply,
        rendering: {
          renderDraftOrigin: (_draftId, actions) => (
            <DraftOriginBar onRewrite={actions.onRewrite} />
          ),
        },
      }}
    >
      <EmailThreadStateProvider value={state}>
        <EmailFormContextProvider
          context={{
            viewerEmail: context.viewerEmail,
            inboxes: context.accounts.inboxes,
            primaryInboxId: context.accounts.primaryId,
          }}
          formOptions={{
            getMessageById: (id) =>
              [parent, threadDraft()].find((shown) => shown.db_id === id),
            getDraftForMessageReply: state.drafts.getDraftForMessage,
          }}
        >
          <ThreadReplyInput
            mobileCompose={
              mobile
                ? { onClose: () => {}, registerClose: () => {} }
                : undefined
            }
            replyingTo={() => parent}
            draft={state.drafts.getDraftForMessage(parent.db_id)}
          />
        </EmailFormContextProvider>
      </EmailThreadStateProvider>
    </EmailThreadViewProvider>
  );
}

function Fixture() {
  useHotKeyRoot();
  const [open, setOpen] = createSignal(true);
  return (
    <QueryClientProvider client={new QueryClient()}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <EntityProvider>
            <UserContextProvider>
              <EmailLinksContextProvider>
                <ChannelDirectoryProvider
                  directory={staticChannelDirectory(() => [])}
                >
                  <QuickAccessProvider>
                    <main class="min-h-screen bg-surface p-4 text-ink">
                      <button onClick={() => setOpen((shown) => !shown)}>
                        {open() ? 'Leave thread' : 'Open thread'}
                      </button>
                      <button onClick={() => setPresent((shown) => !shown)}>
                        {present() ? 'Look away' : 'Come back'}
                      </button>
                      <button onClick={() => setServer(rewritten)}>
                        Rewrite on the server
                      </button>
                      <button onClick={() => setThreadDraft(rewritten)}>
                        Refresh draft
                      </button>
                      <button
                        onClick={() =>
                          setThreadDraft({
                            ...rewritten,
                            db_id: 'replacement-draft',
                          })
                        }
                      >
                        Replace draft identity
                      </button>
                      <button onClick={() => setWriting((value) => !value)}>
                        Toggle shared writing
                      </button>
                      <button onClick={() => finishUpload()}>
                        Complete file upload
                      </button>
                      <input aria-label="Another task" />
                      <button onClick={() => complete('Rewritten reply')}>
                        Complete writing
                      </button>
                      <button onClick={() => complete(undefined)}>
                        Fail writing
                      </button>
                      <output hidden data-testid="instruction">
                        {instruction()}
                      </output>
                      <output hidden data-testid="current-text">
                        {currentText()}
                      </output>
                      <output hidden data-testid="saved-id">
                        {saved().at(-1)?.clientHandles?.draftId}
                      </output>
                      <DraftReplyButton draftReply={draftReply} />
                      <output hidden data-testid="save-count">
                        {saved().length}
                      </output>
                      <output hidden data-testid="saved-body">
                        {decodeBase64Utf8(
                          saved().at(-1)?.draft.body_html ?? ''
                        )}
                      </output>
                      <Show when={open()}>
                        <Thread />
                      </Show>
                    </main>
                  </QuickAccessProvider>
                </ChannelDirectoryProvider>
              </EmailLinksContextProvider>
            </UserContextProvider>
          </EntityProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
initializeLexical();
render(
  () => (
    <Router>
      <Route path="*" component={Fixture} />
    </Router>
  ),
  root
);
