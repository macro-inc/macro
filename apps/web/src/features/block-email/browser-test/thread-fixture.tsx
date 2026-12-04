import '@app/index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessProvider } from '@core/context/quickAccess/QuickAccessProvider';
import { UserContextProvider } from '@core/context/user';
import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { EntityProvider } from '@entity';
import { staticChannelDirectory } from '@queries/channel/directory';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { type Accessor, createSignal, onMount } from 'solid-js';
import { render } from 'solid-js/web';
import type { EmailComposeContext } from '../../email-compose/context/compose-capabilities';
import type { EmailThreadSource } from '../../email-thread/context/email-thread-context';
import type { EmailThread } from '../../email-thread/core/email-thread';
import { createThreadContext } from '../../email-thread/tests/fixtures';
import { EmailThreadSurface } from '../../email-thread/views/email-thread-surface';
import { registerEmailHotkeys } from '../util/emailHotkeys';

declare global {
  interface Window {
    /** How many times mail that arrived in the open thread was marked read. */
    arrivalsSeen?: number;
  }
}

export const fixtureCompose: EmailComposeContext = {
  createRecipientSource: undefined,
  drafts: {
    saveDraft: async () => ({
      draftId: 'draft',
      threadId: 'thread',
      inboxId: 'inbox',
    }),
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
    confirm: async () => false,
    reportError: () => {},
  },
  accounts: {
    inboxes: () => [
      { id: 'inbox', email_address: 'viewer@example.com', settings: {} },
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
    isTouch: () => false,
    isMobile: () => false,
    scheduleEnabled: false,
  },
  editorFiles: {
    readDroppedFiles: () => {},
    makePublic: () => {},
    uploadEditorFiles: () => {},
    uploadDocuments: async () => [],
  },
  viewerEmail: () => 'viewer@example.com',
  recipients: () => [],
  recipientName: (id) => id,
  hasPaidAccess: () => true,
  recordMention: () => {},
};

/**
 * The real desktop thread view in a host frame like Mail's
 * (`EmailDetailView`): the keyboard rests on a focusable frame around the
 * thread, outside its message list, and the thread's keys are the shared
 * `registerEmailHotkeys` on the split's scope, over the real hotkey root.
 */
type FixtureOptions = {
  compose?: EmailComposeContext;
  source?: (base: EmailThreadSource) => EmailThreadSource;
};

function Thread(props: { thread: Accessor<EmailThread> } & FixtureOptions) {
  const compose = props.compose ?? fixtureCompose;
  const [attachHotkeys, scopeId] = useHotkeyDOMScope('fixture-split');
  const [headerClicks, setHeaderClicks] = createSignal(0);
  const base = createThreadContext({ thread: props.thread });
  const threadContext: typeof base = {
    ...base,
    source: props.source ? props.source(base.source) : base.source,
    createCommands: (snapshot) => ({
      ...base.createCommands(snapshot),
      markArrivalSeen: () => {
        window.arrivalsSeen = (window.arrivalsSeen ?? 0) + 1;
        return true;
      },
    }),
  };
  let split!: HTMLDivElement;
  let frame: HTMLDivElement | undefined;
  onMount(() => {
    attachHotkeys(split);
    frame?.focus({ preventScroll: true });
  });
  return (
    <div
      ref={split}
      class="flex h-[600px] w-full max-w-[900px] flex-col bg-surface"
    >
      <EmailThreadSurface
        title="Quarterly update"
        threadId={() => 'thread'}
        context={{
          thread: threadContext,
          compose,
          rendering: {},
        }}
        emailRendering={{
          theme: () => ({
            inkL: 0.2,
            inkC: 0,
            inkH: 0,
            panelL: 1,
            accentL: 0.5,
            accentC: 0.1,
            accentH: 250,
          }),
          resolveImages: async () => {},
        }}
        host={{
          focusContainer: () => frame?.focus({ preventScroll: true }),
          registerKeyboard: (handlers) => {
            registerEmailHotkeys(scopeId, handlers);
            // Enter and Escape on the thread, as `EmailBlockAdapter` registers them.
            registerHotkey({
              hotkey: 'enter',
              scopeId,
              description: 'Reply all to message',
              keyDownHandler: handlers.activate,
              hotkeyToken: TOKENS.block.focus,
              hide: true,
            });
            registerHotkey({
              hotkey: 'escape',
              scopeId,
              description: 'Collapse or unselect message',
              keyDownHandler: handlers.cancel,
              hotkeyToken: TOKENS.email.cancelReply,
              hide: true,
            });
          },
        }}
        header={
          <div class="flex shrink-0 items-center gap-2 p-2">
            <button
              type="button"
              onClick={() => setHeaderClicks((count) => count + 1)}
            >
              Header action
            </button>
            <output data-testid="header-clicks">{headerClicks()}</output>
            <input aria-label="Header field" class="border" />
          </div>
        }
        frame={(content) => (
          <div
            ref={frame}
            data-testid="thread-frame"
            class="relative min-h-0 min-w-0 flex-1"
            tabIndex={-1}
          >
            {content()}
          </div>
        )}
      />
    </div>
  );
}

/** Providers in the order `routes/Root.tsx` mounts them. */
function Fixture(props: { thread: Accessor<EmailThread> } & FixtureOptions) {
  useHotKeyRoot();
  // As `Layout` does: it lets focus moving into the reply make its keys active.
  attachGlobalDOMScope(document.body);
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
                      <Thread {...props} />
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

/** Mounts the thread view over `thread`, which a page may change. */
export function mountThreadFixture(
  thread: Accessor<EmailThread>,
  options: FixtureOptions = {}
) {
  const root = document.getElementById('root');
  if (!root) throw new Error('Fixture root missing');
  render(() => <Fixture thread={thread} {...options} />, root);
}
