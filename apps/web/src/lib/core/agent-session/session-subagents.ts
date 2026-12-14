/**
 * Live state of a parent session's subagent runs, shared between the
 * Active Subagents Dock above the composer and inline `Delegate` tool rows so
 * running rows upgrade in place as soon as subagents progress or finish.
 */

import { modelLabel } from '@core/component/AI/constant/model-label';
import { fireAndForget } from '@core/util/fireAndForget';
import { listSubagentRuns, stopSubagentRun } from '@queries/agents/subagents';
import type {
  ListSubagentRunsResponse,
  SubagentArtifact,
  SubagentRunActionResponse,
  SubagentRunSnapshot,
} from '@service-agent-harness/client';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  onCleanup,
} from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';

export type SubagentTransport = {
  listSubagentRuns: (
    sessionId: string
  ) => Promise<{ isErr: () => boolean; value?: ListSubagentRunsResponse }>;
  stopSubagentRun: (
    sessionId: string,
    runId: string
  ) => Promise<{ isOk: () => boolean; value?: SubagentRunActionResponse }>;
};

const defaultTransport: SubagentTransport = {
  listSubagentRuns,
  stopSubagentRun,
};

type SubagentStoreState = {
  bySession: Record<string, SubagentRunSnapshot[]>;
  byId: Record<string, SubagentRunSnapshot>;
  stopping: Record<string, boolean>;
};

const [state, setState] = createStore<SubagentStoreState>({
  bySession: {},
  byId: {},
  stopping: {},
});

/**
 * How long a delegated run whose session hasn't been seen working yet still
 * counts as starting rather than finished.
 */
export const DELEGATE_START_GAP_MS = 120_000;

const inFlightRefreshes = new Map<string, Promise<void>>();

/** Fetch the latest live + persisted subagent runs for `sessionId`. */
export function refreshSessionSubagents(
  sessionId: string,
  transport: SubagentTransport = defaultTransport
): Promise<void> {
  const existing = inFlightRefreshes.get(sessionId);
  if (existing) return existing;

  const task = (async () => {
    try {
      const result = await transport.listSubagentRuns(sessionId);
      if (result.isErr() || !result.value) return;
      const runs = result.value.runs;
      batch(() => {
        for (const run of runs) {
          setState('byId', run.runId, reconcile(run));
        }
        setState('bySession', sessionId, reconcile(runs, { key: 'runId' }));
      });
    } finally {
      inFlightRefreshes.delete(sessionId);
    }
  })();

  inFlightRefreshes.set(sessionId, task);
  return task;
}

/** Optimistically mark a run stopped and ask the harness to cancel it. */
export async function stopSessionSubagent(
  sessionId: string,
  runId: string,
  transport: SubagentTransport = defaultTransport
): Promise<boolean> {
  if (state.stopping[runId]) return false;
  setState('stopping', runId, true);

  const now = new Date().toISOString();
  batch(() => {
    if (state.byId[runId]) {
      setState('byId', runId, 'status', 'cancelled');
      setState('byId', runId, 'finishedAt', now);
      setState('byId', runId, 'currentTool', null);
    }
    const prevList = state.bySession[sessionId];
    if (prevList) {
      const idx = prevList.findIndex((run) => run.runId === runId);
      if (idx !== -1) {
        setState('bySession', sessionId, idx, 'status', 'cancelled');
        setState('bySession', sessionId, idx, 'finishedAt', now);
        setState('bySession', sessionId, idx, 'currentTool', null);
      }
    }
  });

  try {
    const result = await transport.stopSubagentRun(sessionId, runId);
    fireAndForget(
      refreshSessionSubagents(sessionId, transport),
      'session-subagents'
    );
    return result.isOk();
  } finally {
    setState('stopping', runId, false);
  }
}

/** Drop fetched runs between tests. */
export function resetSessionSubagents(): void {
  inFlightRefreshes.clear();
  setState(reconcile({ bySession: {}, byId: {}, stopping: {} }));
}

/** Reactive live snapshot for a single subagent run by id. */
export function useLiveSubagentRun(
  runId: Accessor<string | undefined>
): Accessor<SubagentRunSnapshot | undefined> {
  return () => {
    const id = runId();
    return id ? state.byId[id] : undefined;
  };
}

/** Whether a stop request is currently in flight for `runId`. */
export function isStoppingSubagent(runId: string): boolean {
  return Boolean(state.stopping[runId]);
}

/**
 * Crisp human badge for a subagent's model & reasoning effort (`Flash`,
 * `Hydrogen`, `Neon Low`, `Neon Med`, `Neon High`, `Opus 5.5`) — never raw slugs.
 */
export function formatSubagentModelBadge(
  model?: string | null,
  reasoningEffort?: string | null,
  tier?: string | null
): string {
  const effort = reasoningEffort?.toLowerCase().trim();
  const effortSuffix =
    effort === 'low'
      ? ' Low'
      : effort === 'medium'
        ? ' Med'
        : effort === 'high'
          ? ' High'
          : '';
  const normalizedTier = tier?.toLowerCase().trim();
  const slug = model?.split('/').at(-1)?.toLowerCase();
  if (normalizedTier === 'flash') {
    return 'Flash';
  }
  if (slug === 'gemini-4-neon') {
    return `Neon${effortSuffix}`;
  }
  if (slug === 'gemini-4-hydrogen') {
    return `Hydrogen${effortSuffix}`;
  }
  if (!model || model === 'auto') {
    if (normalizedTier === 'hydrogen') return 'Hydrogen';
    if (normalizedTier === 'neon_low') return 'Neon Low';
    if (normalizedTier === 'neon_medium') return 'Neon Med';
    if (normalizedTier === 'neon_high') return 'Neon High';
    return 'Auto';
  }
  const label = modelLabel(model);
  return effortSuffix ? `${label}${effortSuffix}` : label;
}

/**
 * Format a live `SubagentArtifact` as Macro's native `<m-document-mention>`
 * XML tag so `ChatMessageMarkdown` renders it as a real clickable entity chip.
 */
export function artifactToMentionXml(artifact: SubagentArtifact): string {
  const payload = JSON.stringify({
    documentId: artifact.id,
    documentName: artifact.title ?? '',
    blockName: artifact.kind || 'md',
    blockParams: {},
  });
  return `<m-document-mention>${payload}</m-document-mention>`;
}

/** Join multiple artifacts into one space-separated mention string for compact chip bars. */
export function artifactsToMentionMarkdown(
  artifacts: readonly SubagentArtifact[]
): string {
  return artifacts.map(artifactToMentionXml).join(' ');
}

const UUID_PAREN_NOISE =
  /\s*\(\s*(?:id\s*[:=]?\s*)?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\s*\)/gi;
const UUID_INLINE_CODE =
  /`[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}`/gi;
const MENTION_TAG_SPLIT =
  /(<m-[a-z-]+-mention>[\s\S]*?<\/m-[a-z-]+-mention>)/gi;

/**
 * Defensive UI cleanup: strip stray raw UUID noise like `(id 6a7265a3-...)`
 * from plain text while preserving `<m-*-mention>` XML tags intact.
 */
export function cleanSubagentMarkdown(text: string): string {
  return text
    .split(MENTION_TAG_SPLIT)
    .map((chunk) => {
      if (chunk.startsWith('<m-') && chunk.endsWith('-mention>')) return chunk;
      return chunk.replace(UUID_PAREN_NOISE, '').replace(UUID_INLINE_CODE, '');
    })
    .join('')
    .trim();
}

const TRANSIENT_STEP_FAILURE =
  /^(?:a\s+step\s+failed|step\s+interrupted)(?:\s*[·:-].*)?$/i;

/**
 * Defensive UI filter: hide transient/retried tool failure text (`"A step
 * failed"`, `"Step interrupted"`) while a subagent is still running and
 * self-correcting. Failure copy only surfaces if the whole run terminates in
 * `failed` or `needs_input`.
 */
export function sanitizeLiveSubagentStep(
  step?: string | null
): string | undefined {
  const trimmed = step?.trim();
  if (!trimmed || TRANSIENT_STEP_FAILURE.test(trimmed)) return undefined;
  return trimmed;
}

/** Filter transient step-failure lines out of a running subagent's step list. */
export function filterLiveSubagentSteps(
  steps: readonly string[] | undefined
): string[] {
  if (!steps) return [];
  const filtered: string[] = [];
  for (const step of steps) {
    const clean = sanitizeLiveSubagentStep(step);
    if (clean) filtered.push(clean);
  }
  return filtered;
}

const POLL_RUNNING_MS = 1500;

/**
 * Subscribe to live subagent runs for a parent session with smart polling:
 * - Fetches immediately when enabled or when `triggerKey` changes (e.g. a new
 *   Delegate tool call lands or a turn settles).
 * - Polls every 1.5s while any run is `running` or `keepPolling()` is true.
 * - Zero overhead when delegation is off and no runs exist.
 */
const EMPTY_RUNS: SubagentRunSnapshot[] = [];

export type SessionSubagents = ReturnType<typeof useSessionSubagents>;

export function useSessionSubagents(options: {
  sessionId: Accessor<string | undefined>;
  enabled: Accessor<boolean>;
  keepPolling?: Accessor<boolean>;
  triggerKey?: Accessor<string | number>;
  transport?: SubagentTransport;
}) {
  const transport = options.transport ?? defaultTransport;
  const runs = createMemo<SubagentRunSnapshot[]>(() => {
    const id = options.sessionId();
    return id ? (state.bySession[id] ?? EMPTY_RUNS) : EMPTY_RUNS;
  });

  const runningRuns = createMemo(() =>
    runs().filter((run) => run.status === 'running')
  );

  // Immediate refresh whenever session, enabled state, or triggerKey changes.
  createEffect(() => {
    const id = options.sessionId();
    const enabled = options.enabled();
    options.triggerKey?.();
    if (!id || !enabled) return;
    fireAndForget(refreshSessionSubagents(id, transport), 'session-subagents');
  });

  // Fast 1.5s poll only while at least one run is active or parent turn is delegating.
  createEffect(() => {
    const id = options.sessionId();
    const shouldPoll =
      Boolean(id) &&
      options.enabled() &&
      (runningRuns().length > 0 || Boolean(options.keepPolling?.()));
    if (!shouldPoll || !id) return;

    const timer = window.setInterval(() => {
      fireAndForget(
        refreshSessionSubagents(id, transport),
        'session-subagents'
      );
    }, POLL_RUNNING_MS);
    onCleanup(() => window.clearInterval(timer));
  });

  return {
    runs,
    runningRuns,
    refresh: () => {
      const id = options.sessionId();
      if (id)
        fireAndForget(
          refreshSessionSubagents(id, transport),
          'session-subagents'
        );
    },
    stop: (runId: string) => {
      const id = options.sessionId();
      if (!id) return Promise.resolve(false);
      return stopSessionSubagent(id, runId, transport);
    },
  };
}
