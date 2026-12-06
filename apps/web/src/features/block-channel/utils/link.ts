import { globalSplitManager } from '@app/signal/splitLayout';
import { URL_PARAMS } from '@block-channel/constants';
import type {
  EntryState,
  OpenSplitResult,
  SplitHandle,
  SplitManager,
} from '@components/app/split-layout/layoutManager';
import type { BlockOrchestrator } from '@core/orchestrator';
import { fireAndForget } from '@core/util/fireAndForget';
import { openInNewSplitForMention } from '@core/util/openInNewSplit';

const CHANNEL_FALLBACK_NAME_STATE_KEY = 'channel.fallbackName';

/**
 * Entry state for a channel split, naming the channel as its opener knows it
 * (a notification, say) until the channel directory names it. Entry state
 * stays in memory, so the name never reaches the URL.
 */
export function channelFallbackNameState(
  name: string | undefined
): EntryState | undefined {
  return name ? { [CHANNEL_FALLBACK_NAME_STATE_KEY]: name } : undefined;
}

/** The name {@link channelFallbackNameState} gave a channel split's entry. */
export function channelFallbackNameFromState(
  state: EntryState | undefined
): string | undefined {
  const name = state?.[CHANNEL_FALLBACK_NAME_STATE_KEY];
  return typeof name === 'string' ? name : undefined;
}

export function getChannelParams(
  messageId: string,
  threadId?: string
): Record<string, string> {
  const params: Record<string, string> = {};
  params[URL_PARAMS.message] = messageId;

  if (threadId) {
    params[URL_PARAMS.thread] = threadId;
  }

  return params;
}

/**
 * Drive an (already-mounted) channel block to a target message through its
 * block handle. The shared last mile for every "go to a channel message"
 * caller — always keyed on the `'channel'` block type so a stale id can't
 * resolve the wrong block.
 */
export async function goToChannelMessage(
  orchestrator: BlockOrchestrator,
  channelId: string,
  messageId: string,
  threadId?: string
) {
  const handle = await orchestrator.getBlockHandle(channelId, 'channel');
  await handle?.goToLocationFromParams(getChannelParams(messageId, threadId));
}

/**
 * Drive an (already-mounted) channel block to its latest message via the
 * block handle — a scroll-to-bottom with no highlight. Used for channel rows
 * that open at their latest activity rather than a targeted message; forces
 * the scroll even when the channel is already open (where `reopen: 'latest'`
 * would otherwise just reactivate the parked split).
 */
export async function goToChannelLatest(
  orchestrator: BlockOrchestrator,
  channelId: string
) {
  const handle = await orchestrator.getBlockHandle(channelId, 'channel');
  await handle?.goToLatest();
}

export async function navigateToChannelMessage(
  orchestrator: BlockOrchestrator,
  channelId: string,
  messageId: string,
  threadId?: string,
  options?: {
    splitManager?: SplitManager;
    preferNewSplit?: boolean;
    /** The split this navigation originates from. */
    sourceHandle?: SplitHandle;
    /** Runs once the destination has actually been applied or reused. */
    onApplied?: VoidFunction;
    /** Names the channel until its directory record loads. */
    fallbackName?: string;
  }
) {
  const splitManager = options?.splitManager ?? globalSplitManager();
  if (!splitManager) return;

  let onApplied = options?.onApplied;
  const reportApplied = () => {
    const callback = onApplied;
    onApplied = undefined;
    callback?.();
  };
  const reportImmediateResult = (result: OpenSplitResult | undefined) => {
    if (!result) return;
    if (result.status === 'opened' || result.status === 'reused') {
      reportApplied();
    }
  };

  const existing = splitManager.getSplitByContent('channel', channelId);
  if (existing) {
    existing.activate();
    reportApplied();
  } else {
    const state = channelFallbackNameState(options?.fallbackName);
    const result = splitManager.openWithSplit(
      {
        type: 'channel',
        id: channelId,
        params: getChannelParams(messageId, threadId),
        ...(state && { state }),
      },
      {
        activate: true,
        referredFrom: null,
        preferNewSplit: options?.preferNewSplit,
        handle: options?.sourceHandle,
        ...(options?.onApplied ? { onApplied: reportApplied } : {}),
      }
    );
    reportImmediateResult(result);
  }

  await goToChannelMessage(orchestrator, channelId, messageId, threadId);
}

/**
 * Open a channel at one of its messages from a reference to it (a mention, a
 * listed message), inside its thread when it is a reply: in a new split on
 * desktop, in place on touch. False when no split layout can open it.
 */
export function openReferencedChannelMessage(target: {
  channelId: string;
  messageId: string;
  /** The thread the message replies in; absent for a thread's root. */
  threadId?: string | null;
  shiftKey: boolean;
  /** Names the caller in a failure report. */
  surface: string;
}): boolean {
  const orchestrator = globalSplitManager()?.getOrchestrator();
  if (!orchestrator) return false;
  fireAndForget(
    navigateToChannelMessage(
      orchestrator,
      target.channelId,
      target.messageId,
      target.threadId && target.threadId !== target.messageId
        ? target.threadId
        : undefined,
      { preferNewSplit: openInNewSplitForMention(target.shiftKey, true) }
    ),
    target.surface
  );
  return true;
}
