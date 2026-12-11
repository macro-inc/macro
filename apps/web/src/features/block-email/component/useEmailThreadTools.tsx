import {
  ChatWithAgentIcon,
  openChatWithAgent,
} from '@app/features/chat/ChatWithAgentButton';
import { useThreadExclusionAction } from '@app/features/crm/thread-exclusion-adapter';
import { downloadEmailMessageEml } from '@app/features/email-message/eml-download-adapter';
import type { EmailThreadListNavigation } from '@app/features/email-thread/context/email-thread-context';
import { useEmailThreadState } from '@app/features/email-thread/context/email-thread-state-context';
import { useEmailThreadViewContext } from '@app/features/email-thread/context/email-thread-view-context';
import { selectEmlMessage } from '@app/features/email-thread/core/thread-messages';
import { useEmailLabelsDialog } from '@app/features/email-view/email-labels';
import {
  emailSenderBucket,
  makeMoveToProjectAction,
} from '@app/features/next-soup/actions';
import { removeTrashedEmailsFromHistory } from '@app/features/next-soup/email-trash-history';
import { useMaybeSoup } from '@app/features/next-soup/soup-context';
import {
  openEntityInSplitFromUnifiedList,
  trashEmails,
  undoTrashWithNotice,
} from '@app/features/next-soup/utils';
import { EmailReminderStatus } from '@app/features/reminders/email-reminder-status';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import type { BlockTool } from '@components/app/block-tool';
import { useMaybePreviewPanel } from '@components/app/PreviewPanel';
import { getPermissions } from '@core/component/SharePermissions';
import { toast } from '@core/component/Toast/Toast';
import {
  getShareDrawerRecipientInput,
  ShareTrigger,
} from '@core/component/TopBar/ShareButton';
import { useShareModal } from '@core/component/TopBar/shareModal';
import {
  ENABLE_EMAIL_SHARING,
  enableEmailLabelManagement,
} from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { TOKENS } from '@core/hotkey/tokens';
import { getActiveCommandByToken, runCommand } from '@core/hotkey/utils';
import { fireAndForget } from '@core/util/fireAndForget';
import { buildEntityData } from '@entity';
import IconShared from '@icon/share.svg';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import CalendarPlusIcon from '@icon/system/regular/calendar-plus.svg';
import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import EnvelopeDotIcon from '@icon/system/regular/envelope-dot.svg';
import EnvelopeOpenIcon from '@icon/system/regular/envelope-open.svg';
import EyeSlashIcon from '@icon/system/regular/eye-slash.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import TaskIcon from '@icon/system/regular/list-checks.svg';
import ProhibitIcon from '@icon/system/regular/prohibit.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import SignalIcon from '@icon/system/regular/wave-sine.svg';
import NoiseIcon from '@icon/system/regular/waveform.svg';
import { LabelIcon } from '@property/tags/LabelPill';
import { useEmailLinksQuery } from '@queries/email/link';
import { queryReadyGate } from '@queries/gate';
import type { JSX } from 'solid-js';

export type EmailThreadToolsOptions = {
  id: string;
  title: string;
  isDraft?: boolean;
  onCreateTask?: () => void;
  onCreateEvent?: () => boolean;
  canCreateEvent?: () => boolean;
  onMarkedUnread?: () => void;
  onDeleted?: () => void;
  /** The Undo of this thread's Trash, before the thread is restored. */
  onTrashUndone?: (threadId: string, undone: Promise<void>) => void;
  listNavigation?: EmailThreadListNavigation;
};

/** Read and done state for a thread header's toggles, with its reminder. */
export type EmailThreadControlState = {
  reminder?: JSX.Element;
  isOwnThread: boolean;
  isDone: boolean;
  isUnread: boolean;
  canToggleDone: boolean;
  onToggleDone: () => void;
  onToggleUnread: () => void;
};

/** Every thread action by name. Each view lists the ones its menu offers. */
export type EmailThreadMenuActions = ReturnType<
  typeof useEmailThreadTools
>['actions'];

export function useEmailThreadTools(props: EmailThreadToolsOptions) {
  const emailCtx = useEmailThreadState();
  const labelDialog = useEmailLabelsDialog();
  const labelManagement = useFeatureFlag(enableEmailLabelManagement);
  const canManageLabels = () => labelManagement().enabled && isOwnThread();
  const openShare = useShareModal(() => {
    const thread = emailCtx.thread();
    if (!thread) return;
    return {
      id: props.id,
      blockAlias: 'email',
      itemType: 'email',
      name: props.title,
      userPermissions: getPermissions(thread.access_level),
    };
  });
  const soup = useMaybeSoup();
  const preview = useMaybePreviewPanel();
  const linksQuery = useEmailLinksQuery();
  const userId = useUserId();
  const moveToProjectAction = makeMoveToProjectAction({
    userId,
  });

  const isInvite = () => {
    const row = soup?.items.get(props.id);
    const entity = row?.original;
    return entity?.type === 'email' && entity.hasIcsAttachment === true;
  };

  const isOwnThread = () => {
    const thread = emailCtx.thread();
    if (!thread || !queryReadyGate(linksQuery)) return false;
    return linksQuery.data.links.some((link) => link.id === thread.link_id);
  };
  // Per-thread CRM exclusions apply to a member's own primary or secondary
  // mailboxes, not promoted shared inboxes whose macro_id is dedicated.
  const isOwnPersonalMailbox = () => {
    const thread = emailCtx.thread();
    const uid = userId();
    if (!thread || !uid || !queryReadyGate(linksQuery)) return false;
    return linksQuery.data.links.some(
      (link) => link.id === thread.link_id && link.macro_id === uid
    );
  };
  const crmPrivacy = useThreadExclusionAction(
    () => props.id,
    isOwnPersonalMailbox,
    () => emailCtx.thread()?.link_id
  );

  const isDone = () => emailCtx.isThreadDone();

  // As the reply row offers it: the latest message has no reply draft and
  // no reply is being written by hand.
  const draftReply = useEmailThreadViewContext().draftReply;
  const offersDraftReply = () => {
    if (
      !draftReply?.available() ||
      draftReply.writing() ||
      draftReply.offline()
    )
      return false;
    if (
      emailCtx.messages.bottomReplyOpen() ||
      emailCtx.mobileReplyComposer.open()
    )
      return false;
    const latest = emailCtx.messages.list().at(-1)?.db_id;
    return !!latest && !emailCtx.drafts.getDraftForMessage(latest);
  };

  const emailEntity = () => {
    const soupEntity = soup?.items.get(props.id)?.original;
    if (soupEntity?.type === 'email') return soupEntity;

    const thread = emailCtx.thread();
    return buildEntityData({
      id: props.id,
      name: props.title,
      blockName: 'email',
      projectId: thread?.project_id ?? undefined,
      isRead: thread?.is_read,
      isDraft: props.isDraft,
      done: thread ? !thread.inbox_visible : undefined,
    });
  };

  // The thread's own Signal or Noise placement, when the list row that opened
  // it said; unknown offers both sender moves, as in Search.
  const senderBucket = () => emailSenderBucket(emailEntity());

  // A thread belongs to the mailbox it came to, so being its owner is being
  // one of the user's inboxes; the row's ownerId isn't known before it loads.
  const canMoveToFolder = () => {
    const entity = emailEntity();
    return !!entity && moveToProjectAction.canMoveType(entity) && isOwnThread();
  };

  const moveToFolder = () => {
    const entity = emailEntity();
    if (!entity || !canMoveToFolder()) return;
    fireAndForget(moveToProjectAction.execute([entity]), 'email-thread-tools');
  };

  // A send-only thread is permanently done, so neither half of the toggle
  // does anything — hide it rather than offer a no-op.
  const showMarkDoneToggle = () => !isDone() || emailCtx.canMarkThreadNotDone();

  const toggleMarkDone = () => {
    if (isDone()) {
      emailCtx.markThreadNotDone();
      return;
    }
    if (props.listNavigation) {
      fireAndForget(
        props.listNavigation.markDone(emailCtx.archiveThread),
        'email-thread-tools'
      );
      return;
    }
    // In a preview, the host's own Mark done takes what it shows and moves on.
    if (preview?.markDone()?.()) return;
    // Prefer the active Mark done command so it drives soup navigation and
    // notifications; fall back to archiving the thread directly. A command
    // can be found but still decline (condition/handler returns false, e.g.
    // the triage registration when not opened from inbox/mail), so gate on
    // it actually capturing.
    const command = getActiveCommandByToken(TOKENS.entity.action.markDone);
    if (command && runCommand(command).commandCaptured) return;
    emailCtx.archiveThread();
  };

  const toggleMarkUnread = () => {
    if (emailCtx.isThreadMarkedUnread()) {
      emailCtx.markThreadRead();
    } else if (emailCtx.markThreadUnread()) {
      props.onMarkedUnread?.();
    }
  };

  const trashThread = () => {
    const thread = emailCtx.thread();
    if (!thread?.db_id) return;

    // Calculate next row before trashing so we can navigate to it
    const nextRow = (() => {
      if (!soup) return undefined;
      const currentIndex = soup.focus.index();
      return soup.items.at(currentIndex + 1) ?? soup.items.at(currentIndex - 1);
    })();

    const handle = trashEmails([{ id: thread.db_id, linkId: thread.link_id }]);

    if (props.onDeleted) {
      props.onDeleted();
    } else if (soup && nextRow) {
      soup.selection.clear();
      soup.focus.set(nextRow.id);
      fireAndForget(
        openEntityInSplitFromUnifiedList(nextRow.original, {}),
        'email-thread-tools'
      );
    }
    const releaseHistory = removeTrashedEmailsFromHistory([thread.db_id]);

    const toastId = toast.success('Moved to Trash', {
      dismissStyle: 'icon',
      actionLayout: 'inline',
      actions: [
        {
          label: 'Undo',
          icon: ArrowCounterClockwise,
          onClick: () => {
            if (toastId != null) toast.dismiss(toastId);
            // A host that shows the thread again confirms the Undo; one
            // that left it restores it off screen.
            const undone = undoTrashWithNotice(handle, {
              restored: () => {
                releaseHistory();
                if (!props.onTrashUndone) toast.success('Restored from Trash');
              },
              failed: () => toast.failure('Failed to restore from Trash'),
            });
            props.onTrashUndone?.(thread.db_id, undone);
            fireAndForget(undone, 'email.trash.undo');
          },
          // A host that hands the keyboard on after Undo keeps it off this button.
          keepFocus: props.onTrashUndone !== undefined,
        },
      ],
      duration: 10_000,
    });

    handle.done.catch(() => {
      // A failed Trash puts the thread back, as Undo does.
      releaseHistory();
      toast.failure('Failed to move to Trash');
    });
  };

  const emlMessage = () => {
    const thread = emailCtx.thread();
    return thread ? selectEmlMessage(thread) : undefined;
  };

  const downloadEml = () => {
    const message = emlMessage();
    if (!message) return;
    fireAndForget(downloadEmailMessageEml(message), 'email-thread-tools');
  };

  const shareTool: BlockTool = {
    group: 'sharing',
    label: 'Share',
    icon: IconShared,
    action: openShare,
    condition: () => ENABLE_EMAIL_SHARING,
    buttonComponent: () => (
      <ShareTrigger onClick={openShare} id={props.id} blockType="email" />
    ),
    focusTarget: getShareDrawerRecipientInput,
  };

  const actions = {
    labels: {
      group: 'file',
      get label() {
        return t('emailViews.labels');
      },
      icon: LabelIcon,
      condition: canManageLabels,
      action: () => {
        const thread = emailCtx.thread();
        if (thread && canManageLabels())
          labelDialog.open({ threadId: thread.db_id, linkId: thread.link_id });
      },
    },
    markDone: {
      label: 'Mark Done',
      icon: CheckCircleIcon,
      action: toggleMarkDone,
      condition: () => isOwnThread() && !isDone(),
      hotkeyToken: TOKENS.entity.action.markDone,
    },
    markNotDone: {
      label: 'Mark Not Done',
      icon: ArrowCounterClockwise,
      action: toggleMarkDone,
      condition: () =>
        isOwnThread() && isDone() && emailCtx.canMarkThreadNotDone(),
      hotkeyToken: TOKENS.entity.action.markNotDone,
    },
    markUnread: {
      label: 'Mark Unread',
      icon: EnvelopeDotIcon,
      action: toggleMarkUnread,
      condition: () => isOwnThread() && !emailCtx.isThreadMarkedUnread(),
      hotkeyToken: TOKENS.entity.action.markUnread,
    },
    markRead: {
      label: 'Mark Read',
      icon: EnvelopeOpenIcon,
      action: toggleMarkUnread,
      condition: () => isOwnThread() && emailCtx.isThreadMarkedUnread(),
      hotkeyToken: TOKENS.entity.action.markRead,
    },
    askMacro: {
      label: 'Ask Macro',
      icon: ChatWithAgentIcon,
      action: () => {
        const threadId = emailCtx.thread()?.db_id;
        if (!threadId) return;
        fireAndForget(
          openChatWithAgent({
            type: 'email',
            id: threadId,
            name: props.title,
          }),
          'email-thread-tools'
        );
      },
      condition: () => !!emailCtx.thread()?.db_id,
    },
    draftReply: {
      get label() {
        return t('emailThread.draftReply');
      },
      icon: SparkleIcon,
      action: () => draftReply?.draft(),
      condition: offersDraftReply,
    },
    createTask: {
      label: 'Create task',
      icon: TaskIcon,
      action: () => props.onCreateTask?.(),
      condition: () => !!props.onCreateTask && !!emailCtx.thread()?.db_id,
    },
    createEvent: {
      get label() {
        return t('entityActions.createEvent');
      },
      icon: CalendarPlusIcon,
      action: () => props.onCreateEvent?.(),
      condition: () => props.canCreateEvent?.() === true,
      hotkeyToken: TOKENS.email.createEvent,
    },
    share: shareTool,
    moveToFolder: {
      group: 'file',
      label: 'Move to folder',
      icon: FolderIcon,
      action: moveToFolder,
      condition: () => {
        const entity = emailEntity();
        return !!entity && canMoveToFolder();
      },
    },
    downloadEml: {
      group: 'file',
      get label() {
        return t('entityActions.downloadEml');
      },
      icon: DownloadIcon,
      action: downloadEml,
      condition: () => !!emlMessage(),
    },
    trash: {
      group: 'delete',
      label: 'Delete',
      icon: TrashIcon,
      action: trashThread,
      condition: isOwnThread,
      hotkeyToken: TOKENS.email.trash,
    },
    senderToSignal: {
      group: 'sender',
      label: 'Sender → Signal',
      icon: SignalIcon,
      action: () => emailCtx.markSenderSignal(),
      condition: () =>
        isOwnThread() &&
        emailCtx.canActOnSender() &&
        senderBucket() !== 'signal',
    },
    senderToNoise: {
      group: 'sender',
      label: 'Sender → Noise',
      icon: NoiseIcon,
      action: () => emailCtx.markSenderNoise(),
      condition: () =>
        isOwnThread() &&
        emailCtx.canActOnSender() &&
        senderBucket() !== 'noise',
    },
    excludeFromCrm: {
      group: 'sharing',
      get label() {
        return crmPrivacy.label();
      },
      get disabledReason() {
        return crmPrivacy.disabledReason();
      },
      icon: EyeSlashIcon,
      action: crmPrivacy.toggle,
      condition: crmPrivacy.visible,
    },
    blockSender: {
      group: 'sender',
      label: 'Block Sender',
      icon: ProhibitIcon,
      action: () => emailCtx.blockSender(),
      condition: () => isOwnThread() && emailCtx.canActOnSender(),
    },
  } satisfies Record<string, BlockTool>;

  return {
    openShare,
    isInvite,
    emailEntity,
    permissions: () => getPermissions(emailCtx.thread()?.access_level),
    actions,
    controls: {
      get reminder() {
        const entity = emailEntity();
        return entity && isOwnThread() ? (
          <EmailReminderStatus
            grouped
            entity={entity}
            onSaved={async () => {
              const navigation = props.listNavigation;
              if (navigation?.afterReminderSaved)
                await navigation.afterReminderSaved();
              else if (navigation?.canNext()) navigation.next();
              else if (navigation?.canPrevious()) navigation.previous();
            }}
          />
        ) : undefined;
      },
      get isOwnThread() {
        return isOwnThread();
      },
      get isDone() {
        return isDone();
      },
      get isUnread() {
        return emailCtx.isThreadMarkedUnread();
      },
      get canToggleDone() {
        return showMarkDoneToggle();
      },
      onToggleDone: toggleMarkDone,
      onToggleUnread: toggleMarkUnread,
    } satisfies EmailThreadControlState,
  };
}
