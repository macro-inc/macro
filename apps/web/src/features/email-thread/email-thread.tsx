import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useUserContext } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { InlineFetchedEntityTagsPill, LabelsMenuPill } from '@property/tags';
import { useInboxEmail } from '@queries/email/inbox-email';
import { useShownThreadLabels } from '@queries/email/thread-labels';
import { Skeleton } from '@ui';
import { Suspense } from 'solid-js';
import { useCalendarPreferences } from '../calendar/utils/preferences';
import { createEmailComposeContext } from '../email-compose/compose-adapter';
import { createEmailComposeHost } from '../email-compose/compose-host-adapter';
import {
  createEmailAttachmentOpener,
  downloadEmailAttachment,
} from '../email-message/attachment-action-adapter';
import type { CalendarInvitation } from '../email-message/core/calendar-invitation';
import type {
  EmailAttachment,
  EmailMessage,
} from '../email-message/core/email-message';
import { operationSettled } from '../email-message/core/message-operation';
import {
  carriesReadReceiptPixel,
  showsReadReceiptPixel,
} from '../email-message/core/read-receipt';
import { EmailMessageOperation } from '../email-message/email-message-operation';
import { createEmailRenderingContext } from '../email-message/rendering-adapter';
import { EmailSenderIcon } from '../email-message/sender-icon-adapter';
import type { InvitationRenderOptions } from '../email-message/views/email-message';
import { SuggestionDraftOrigin } from '../suggestions/draft-origin';
import {
  type CalendarInvitationOpenTarget,
  EmailCalendarInvitation,
} from './calendar-invitation';
import type {
  EmailThreadContext,
  EmailThreadSource,
} from './context/email-thread-context';
import type { EmailThreadOrganizationStatus } from './context/email-thread-view-context';
import { createDraftReplyAdapter } from './draft-reply-adapter';
import { EmailThreadOperations } from './email-thread-operations';
import { refreshOnNewMail } from './primitives/new-mail-refresh';
import { createOptimisticThreadSend } from './primitives/optimistic-send';
import { emailThreadOrder } from './primitives/thread-order';
import { createThreadReadReceipts } from './read-receipts';
import { createThreadActionAdapter } from './thread-action-adapter';
import { createThreadPresence } from './thread-presence-adapter';
import {
  EmailThreadSurface,
  type EmailThreadSurfaceProps,
} from './views/email-thread-surface';

export type EmailThreadProps = Omit<
  EmailThreadSurfaceProps,
  'context' | 'emailRendering'
> & {
  source: EmailThreadSource;
  openCalendar?: (target: CalendarInvitationOpenTarget) => void;
};

/** App-facing composition. Import the surface or primitives for isolated tests. */
export function EmailThread(props: EmailThreadProps) {
  // The host's load gate already owns the live query. Reuse its source so
  // mounting the body does not start a second disk read/network request.
  const [calendarPreferences] = useCalendarPreferences();
  const user = useUserContext();
  const compose = createEmailComposeContext();
  const source = createOptimisticThreadSend(props.source, compose);
  const viewerEmail = useInboxEmail(() => source.thread()?.link_id);
  const threadContext: EmailThreadContext = {
    source,
    viewerEmail,
    viewerLoading: user.isLoading,
    isTouch: isTouchDevice,
    order: emailThreadOrder,
    present: createThreadPresence(),
    // Thread addresses remain scoped to the thread; personal suggestions come
    // from each open composer's directory source, not a retained address book.
    recipients: () => [],
    createCommands: (snapshot) =>
      createThreadActionAdapter(source.id, snapshot),
  };
  const draftReply = createDraftReplyAdapter({
    threadId: source.id,
    owned: () => source.thread()?.access_level === 'owner',
    refresh: source.refresh,
  });
  const rendering = createEmailRenderingContext();
  const viewContext = {
    copySubject: async (subject: string) => {
      try {
        await navigator.clipboard.writeText(subject);
        return true;
      } catch {
        compose.notices.feedback.failure('Unable to copy subject');
        return false;
      }
    },
    thread: threadContext,
    draftReply: draftReply.capability,
    compose,
    composeHost: createEmailComposeHost(),
    rendering: {
      renderOrganizationStatus: (status: EmailThreadOrganizationStatus) => (
        <EmailThreadOperations
          threadId={source.id()}
          enabled={source.thread()?.access_level === 'owner'}
          announceRead={status.announceRead()}
        />
      ),
      renderOperation: (message: EmailMessage) =>
        message.operation && !operationSettled(message.operation) ? (
          <EmailMessageOperation message={message} />
        ) : undefined,
      renderDraftOrigin: (
        draftId: string,
        actions: { onRewrite: () => void }
      ) =>
        draftReply.renderOrigin(
          draftId,
          actions,
          <SuggestionDraftOrigin
            draftId={draftId}
            onRewrite={actions.onRewrite}
            rewriteDisabled={!draftReply.capability.available()}
          />
        ),
      renderTags: () => (
        <Suspense
          fallback={
            <Skeleton.Root label="Loading tags" class="inline-flex">
              <Skeleton.Box radius="full" class="h-6 w-24" />
            </Skeleton.Root>
          }
        >
          <InlineFetchedEntityTagsPill
            entityId={props.threadId()}
            entityType="THREAD"
            showAddButton
          />
        </Suspense>
      ),
      renderLabels: () => <EmailThreadLabels threadId={props.threadId()} />,
      renderInvitation: (
        message: EmailMessage,
        invitation: CalendarInvitation,
        options?: InvitationRenderOptions
      ) => (
        <EmailCalendarInvitation
          threadId={props.threadId()}
          messageId={message.db_id}
          invitation={invitation}
          hour12={calendarPreferences.timeFormat !== '24-hour'}
          openCalendar={props.openCalendar}
          onNavigate={options?.onNavigate}
          inCalendarFile={options?.inCalendarFile}
        />
      ),
      openAttachment: createEmailAttachmentOpener(),
      downloadAttachment: (attachment: EmailAttachment) => {
        fireAndForget(downloadEmailAttachment(attachment), 'email-attachment');
      },
      renderAvatar: (message: EmailMessage) => (
        <EmailSenderIcon message={message} />
      ),
      readReceipt: createThreadReadReceipts(() => props.threadId()),
      showReadReceiptPixel: (message: EmailMessage) =>
        showsReadReceiptPixel(message, compose.accounts.inboxes()) &&
        carriesReadReceiptPixel(message, rendering.readReceiptPixels ?? []),
    },
  };
  refreshOnNewMail(useGlobalNotificationSource(), source);
  return (
    <EmailThreadSurface
      {...props}
      context={viewContext}
      emailRendering={rendering}
    />
  );
}

function EmailThreadLabels(props: { threadId: string }) {
  const labels = useShownThreadLabels(() => props.threadId);
  return <LabelsMenuPill labels={labels()} />;
}
