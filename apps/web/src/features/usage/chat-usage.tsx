import { useSettingsState } from '@core/constant/SettingsState';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  invalidateAiBillingSummary,
  useAiBillingSummaryQuery,
} from '@queries/auth/ai-billing';
import { queryReadyGate } from '@queries/gate';
import { createEffect, on, Show } from 'solid-js';
import { useAiUsagePreview } from '../paywall/ai-usage-preview';
import { ChatUsageMeter } from './components/chat-usage-meter';
import { ChatUsageNotice } from './components/chat-usage-notice';
import { chatUsage } from './core/chat-usage';

/**
 * AI usage for an AI composer: a meter for its controls and a notice for
 * above it, both opening Settings › Usage. Each renders nothing until the
 * usage summary has loaded, and nothing on unmetered plans. Pass `busy` (the
 * agent is replying) to read usage again when each reply ends.
 */
export function createChatUsage(options?: { busy?: () => boolean }) {
  const summary = useAiBillingSummaryQuery();
  const preview = useAiUsagePreview();
  const { openSettings } = useSettingsState();
  createEffect(
    on(
      () => options?.busy?.() ?? false,
      (busy, wasBusy) => {
        if (wasBusy && !busy)
          fireAndForget(invalidateAiBillingSummary(), 'ai-usage');
      },
      { defer: true }
    )
  );
  const usage = () => {
    const snapshot = preview.withPreview(
      queryReadyGate(summary) ? summary.data : undefined
    );
    return snapshot ? chatUsage(snapshot) : undefined;
  };
  const open = () => openSettings('Usage');
  return {
    meter: () => (
      <Show when={usage()}>
        {(value) => <ChatUsageMeter usage={value()} onOpen={open} />}
      </Show>
    ),
    /** `floating` for a composer that floats over content (the phone pill). */
    notice: (floating?: boolean) => (
      <Show when={usage()}>
        {(value) => (
          <ChatUsageNotice usage={value()} onOpen={open} floating={floating} />
        )}
      </Show>
    ),
  };
}
