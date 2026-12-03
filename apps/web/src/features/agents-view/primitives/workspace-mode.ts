import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableComposerAutoMode } from '@core/constant/featureFlags';
import { createMemo, createSignal } from 'solid-js';
import type { AgentsMode } from '../core/mode';

/**
 * Whether the new-conversation composer starts chat agents (Chat) or coding
 * agents (Code). Every composer opens in Chat; a choice lasts only while it
 * is mounted. With {@link enableComposerAutoMode} the composer is `unified`:
 * it has no mode switch, and the agent picked, or its repository toggle, sets
 * the mode.
 */
export function createWorkspaceMode() {
  const flag = useFeatureFlag(enableComposerAutoMode);
  // The flag finishing its load must not look like a change to its readers.
  const unified = createMemo(() => flag().enabled);
  const [mode, setMode] = createSignal<AgentsMode>('chat');
  return { mode, setMode, unified };
}
