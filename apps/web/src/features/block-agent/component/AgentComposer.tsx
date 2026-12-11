import { ChatSessionInput } from '@app/features/agents-view/components/ChatComposer';
import { UnifiedModelSelector } from '@app/features/agents-view/model-selector';
import {
  resolveSelection,
  selectionForModel,
} from '@core/component/AI/constant/model-channels';
import {
  catalogModelLabel,
  modelLabel,
} from '@core/component/AI/constant/model-label';
import { nativeSpeeds, resolveSpeed } from '@core/component/AI/constant/speed';
import {
  preferredSpeed,
  preferredSpeedRevision,
  setPreferredSpeed,
} from '@core/component/AI/signal/speed';

/**
 * The session's composer container: reads the session from context and drives
 * the shared AI composer (`ChatSessionInput`, the same input as Home and the
 * Agents page) with derived props. Every in-flight state it shows
 * comes from the fold. The composer also holds the model selector while a
 * combined model-and-effort change waits for runtime confirmation.
 */

import { isMacroHarness } from '@app/features/agents-view/core/agent-kind';
import { useOptionalChanges } from '@app/features/changes/context/changes-controller';
import { createChatUsage } from '@app/features/usage/chat-usage';
import {
  type InputAttachmentData,
  uploadInputAttachments,
} from '@channel/Input';
import { useSessionSubagents } from '@core/agent-session/session-subagents';
import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { uploadFile } from '@core/util/upload';
import { useAgentCapabilitiesQuery } from '@queries/agents/capabilities';
import type { AgentAction } from '@service-agent-harness/generated/schemas';
import { isNoRuntimeAccessError } from '@service-agent-harness/no-runtime-access';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { useAgentSession } from '../context/AgentSessionContext';
import {
  createSessionAttachmentTracker,
  createSessionComposerDraft,
} from '../primitives/session-composer-draft';
import {
  changingConfig,
  changingModel,
  hasPendingStop,
} from '../state/control-message';
import {
  type EffortSelection,
  effortConfigOption,
  selectConfigOption,
} from '../state/session-config';
import { shownSessionModel, shownSessionModels } from '../state/session-model';
import { detectSubagentActivity } from '../state/subagent-activity';
import { ComposerNotice, type QueuedPromptItem, QueuedPrompts } from '../ui';
import { PermissionRequest } from './PermissionRequest';
import { promptActionOf } from './prompt-action';
import { SubagentDock } from './SubagentDock';
import { ToolApprovalRequest } from './ToolApprovalRequest';

export function AgentComposer(props: {
  /**
   * Whether the composer opens focused. The block adapter decides, from the
   * split layout and j/k navigation — same contract as Chat and Channel.
   */
  autofocus?: boolean;
}) {
  const {
    session,
    selectModel,
    displayName,
    userId,
    interactions,
    toolApprovals,
    issue,
    loadFailed,
    messages,
    metadata,
    pending,
    queue,
    steer,
    steerFailed,
    turn,
    registerQuoteInsert,
    initialInput,
    sessionId,
  } = useAgentSession();
  const persistedDraft = createSessionComposerDraft(
    sessionId,
    () => initialInput
  );
  const changes = useOptionalChanges();
  const readOnly = () => session()?.canEdit === false;

  // The fold speculates the action the moment it is issued, so success is
  // observed there; only a refusal needs saying here.
  const act = async (action: AgentAction, failure: string) => {
    if (readOnly()) return;
    try {
      const result = await issue(action);
      // A stopped agent says why in the transcript instead.
      if (result?.isErr() && !result.error.some(isNoRuntimeAccessError))
        toast.failure(failure);
    } catch {
      toast.failure(failure);
    }
  };

  const [configuring, setConfiguring] = createSignal(false);
  /**
   * A running session moves only when someone picks: a channel row moves it
   * to that channel's newest model in the runtime's catalog, never later.
   */
  const chooseModel = async (choice: string, selection?: EffortSelection) => {
    if (readOnly() || configuring()) return false;
    const model = resolveSelection(choice, runtimeModels());
    if (!model) return false;
    const resetSpeed = !selection && isMacroHarness(session()?.harness);
    const speedRevision = preferredSpeedRevision();
    setConfiguring(true);
    try {
      await selectModel(model, selection);
      if (resetSpeed && speedRevision === preferredSpeedRevision())
        setPreferredSpeed('standard');
      return true;
    } catch (error) {
      toast.failure(
        error instanceof Error
          ? error.message
          : 'The model settings could not be changed'
      );
      return false;
    } finally {
      setConfiguring(false);
    }
  };

  const effort = () => effortConfigOption(metadata()?.configOptions ?? []);
  // Session currentValue changes after confirmation; discovery retains the model default.
  const defaultCapabilities = useAgentCapabilitiesQuery(() => {
    const source = session()?.harness;
    const harness = isMacroHarness(source) ? 'in-memory' : source;
    const model = metadata()?.model;
    if (
      !model ||
      !effort() ||
      (harness !== 'in-memory' && harness !== 'cursor')
    )
      return;
    return { harness, model };
  });
  const defaultEffortValue = () =>
    effortConfigOption(
      defaultCapabilities.isSuccess
        ? defaultCapabilities.data.configOptions
        : []
    )?.currentValue;
  /** Macro's tier option, when the current model offers more than standard.
   * Other harnesses' speed values are theirs to interpret, so they are left alone. */
  const speedOption = () => {
    if (!isMacroHarness(session()?.harness)) return;
    const option = selectConfigOption(
      metadata()?.configOptions ?? [],
      'speed',
      'speed'
    );
    const offered = nativeSpeeds(
      option?.options.map((choice) => choice.value) ?? []
    );
    return option && offered ? { id: option.id, option, offered } : undefined;
  };
  // Strictly transcript-driven: zero `/subagents` requests on Flag-OFF sessions
  // that have no Macro `Delegate`/`StopRun`/`MessageRun` calls or completion events.
  const subagentActivity = createMemo(
    () => detectSubagentActivity(messages(), metadata()?.notifications ?? []),
    undefined,
    {
      equals: (a, b) =>
        a.hasActivity === b.hasActivity &&
        a.triggerCount === b.triggerCount &&
        a.hasActiveTool === b.hasActiveTool,
    }
  );
  const subagentTriggerKey = createMemo(() => {
    const activity = subagentActivity();
    if (!activity.hasActivity) return '';
    return `${activity.triggerCount}:${activity.hasActiveTool ? 'active' : 'idle'}`;
  });
  const subagents = useSessionSubagents({
    sessionId,
    enabled: () =>
      Boolean(sessionId()) && !pending() && subagentActivity().hasActivity,
    keepPolling: () => subagentActivity().hasActiveTool,
    triggerKey: subagentTriggerKey,
  });
  const speed = () => {
    const tiers = speedOption();
    return tiers ? resolveSpeed(preferredSpeed(), tiers.offered) : undefined;
  };
  const changingEffort = () => {
    const option = effort();
    return option ? changingConfig(messages(), option.id) : undefined;
  };

  const sessionModel = (): string | undefined => {
    const model = metadata()?.model ?? undefined;
    return model && shownSessionModel(model, session()?.harness);
  };

  const runtimeModels = createMemo(() =>
    shownSessionModels(metadata()?.supportedModels ?? [], session()?.harness)
  );

  const catalog = createMemo(() =>
    runtimeModels().map((option) => ({
      id: option.id,
      label: modelLabel(option.id, option.name, option.description),
      group: option.group ?? undefined,
    }))
  );

  /** An older release checks its own row, so its channel's row offers the newer one. */
  const shownModelSelection = () => {
    const model =
      changingModel(messages(), metadata()?.model ?? null) ?? sessionModel();
    return model ? selectionForModel(model, catalog()) : undefined;
  };

  // A turn is open in some form: the send button becomes a stop square and
  // prompts sent now wait in the server queue behind it. A stop the fold has
  // speculated already reads as done - the button goes back to send with the
  // rest of the transcript, and the log confirms the end of the turn later.
  const busy = () => {
    const state = turn();
    return (
      state === 'starting' ||
      state === 'running' ||
      state === 'blocked' ||
      resuming()
    );
  };
  // The runtime is gone and the user has asked it for something anyway, so
  // the service is bringing its sandbox back before it can deliver. There is
  // no signal for this on the wire; it is the one honest inference from a
  // disconnected runtime and a pending action of ours. The wake is a turn in
  // all but name, so it can be stopped - and a pending stop ends it here as
  // it does everywhere else, before the log says so.
  const resuming = () =>
    turn() === 'disconnected' &&
    messages().some((message) => message.pending) &&
    !hasPendingStop(messages());
  const usage = createChatUsage();

  const pendingPermissions = () =>
    interactions.pending().filter((request) => request.kind === 'permission');
  const pendingElicitation = () =>
    interactions.pending().some((request) => request.kind === 'elicitation');
  // Files dropped, pasted, or picked into the composer. Every one goes to
  // the static file service - documents too, not only media - because the
  // agent can only reach a file by a URL it can fetch. The chips and the
  // upload flow are the channel composer's.
  const attachmentTracker = createSessionAttachmentTracker(sessionId);
  const attachFiles = (files: File[]) => {
    if (readOnly()) return;
    fireAndForget(
      uploadInputAttachments({
        files,
        tracker: attachmentTracker,
        uploadFile: (file) =>
          uploadFile(file, 'static', { hideProgressIndicator: true }),
      }),
      'agent-composer'
    );
  };
  // Attachments ride the prompt action itself, so they take the same path as
  // the text: issued once, speculated by the fold, and queued server-side
  // behind a running turn with the files still on them.
  const send = async (markdown: string, attachments: InputAttachmentData[]) => {
    if (readOnly() || configuring()) return;
    const meta = metadata();
    const tiers = speedOption();
    const tier = speed();
    if (meta?.model && tiers && tier && tiers.option.currentValue !== tier) {
      setConfiguring(true);
      try {
        await selectModel(meta.model, { configId: tiers.id, value: tier });
      } catch {
        persistedDraft.setDraft(markdown);
        toast.failure('The speed setting could not be applied. Please retry.');
        return;
      } finally {
        setConfiguring(false);
      }
    }
    if (readOnly()) {
      persistedDraft.setDraft(markdown);
      return;
    }
    // Queued review notes ride this send: taking them here marks them sent
    // before the prompt is issued, so a second Enter cannot post them again
    // as their own queued prompt (which would then stop-and-flush).
    const notes = changes?.consumeSendableNotes() ?? '';
    const prompt = [markdown, notes]
      .filter((part) => part.length > 0)
      .join('\n\n');
    fireAndForget(
      act(promptActionOf(prompt, attachments), 'The message could not be sent'),
      'agent-composer'
    );
    attachmentTracker.clearAttachments();
  };

  // Focus plumbing between the input and the queue list above it: Up at the
  // start of the input lands on the bottom (next-to-dispatch) queue row, and
  // Down past that row comes back. Plain variables, read only at call time.
  let focusQueueBottom: (() => void) | undefined;
  let focusInput: (() => void) | undefined;
  const restoreInputFocus = (event: Event) => {
    if (!isTouchDevice()) return;
    event.preventDefault();
    focusInput?.();
  };

  // The server queue's entries, shaped for display: prompt text as-is, and
  // attribution only when somebody other than the current user queued it —
  // one's own waiting prompts need no byline.
  const queuedItems = (): QueuedPromptItem[] =>
    queue.entries().map((entry) => {
      const actor = entry.actorUserId ?? undefined;
      return {
        actionId: entry.actionId,
        kind: entry.kind,
        prompt: entry.prompt ?? undefined,
        attachments: entry.attachments,
        queuedBy: actor && actor !== userId() ? displayName(actor) : undefined,
        sendFailed: steerFailed().has(entry.actionId),
      };
    });

  // Each queued row offers Steer while a turn is in flight (or winding down).
  const canSteer = () => (busy() || turn() === 'stopping') && !readOnly();
  // Enter on an empty composer presses the top row's Steer. The list renders
  // newest-first, so the top row is the last entry in dispatch order: the
  // message the user just queued.
  const steerTopRow = () => {
    const top = queuedItems().at(-1);
    return canSteer() && top ? () => steer(top.actionId) : undefined;
  };

  return (
    <>
      <Show when={queuedItems().length > 0}>
        <div class="pb-1.5">
          <div class="mb-1 px-1 text-xs text-ink-muted">
            {queuedItems().length} queued
          </div>
          <div class="max-h-[25dvh] overflow-y-auto overscroll-contain">
            <QueuedPrompts
              items={queuedItems()}
              disabled={readOnly()}
              onEdit={(actionId, prompt) =>
                readOnly() ? undefined : queue.edit(actionId, prompt)
              }
              onRemove={(actionId) => {
                if (!readOnly())
                  fireAndForget(queue.remove(actionId), 'agent-composer');
              }}
              onSteer={canSteer() ? (actionId) => steer(actionId) : undefined}
              onNavigateBelow={() => focusInput?.()}
              registerFocusFromBelow={(focus) => {
                focusQueueBottom = focus;
              }}
            />
          </div>
        </div>
      </Show>
      {usage.notice()}
      <Show when={resuming()}>
        <ComposerNotice text="Waking the agent's sandbox…" active />
      </Show>
      <Show when={pendingElicitation()}>
        <ComposerNotice
          text={
            interactions.canAnswer()
              ? 'The agent is waiting for your answer above; Skip lets it continue without one. Messages sent now are queued.'
              : 'The agent is waiting for an editor to answer above. Messages sent now are queued.'
          }
        />
      </Show>
      <For each={pendingPermissions()}>
        {(permission) => (
          <div class="mb-2 min-w-0">
            <PermissionRequest request={permission} />
          </div>
        )}
      </For>
      <For each={toolApprovals.pending()}>
        {(approval) => (
          <div class="mb-2 min-w-0">
            <ToolApprovalRequest request={approval} />
          </div>
        )}
      </For>
      <Show when={subagents.runningRuns().length > 0}>
        <SubagentDock
          runs={subagents.runs()}
          readOnly={readOnly()}
          onStop={(runId) =>
            fireAndForget(subagents.stop(runId), 'agent-composer')
          }
        />
      </Show>
      <ChatSessionInput
        initialInput={initialInput}
        draft={persistedDraft.draft()}
        onDraftChange={persistedDraft.setDraft}
        // Otherwise the composer's own hint, the same as Home's.
        {...(readOnly()
          ? { placeholder: 'You have view-only access to this agent session' }
          : {})}
        readOnly={readOnly()}
        autofocus={props.autofocus}
        busy={busy()}
        // Prompts go straight to the service, so sending needs a session to
        // post to — a block whose create is still on the wire can be typed
        // into, but not sent from, until the id lands.
        disabled={loadFailed() || pending() || readOnly() || configuring()}
        commands={() => metadata()?.availableCommands ?? []}
        onSend={(markdown, attachments) =>
          fireAndForget(send(markdown, attachments), 'agent-composer')
        }
        onEnterEmpty={steerTopRow()}
        onStop={() =>
          fireAndForget(
            act({ type: 'stop' }, 'The agent could not be stopped'),
            'agent-composer'
          )
        }
        modelName={catalogModelLabel(sessionModel(), runtimeModels())}
        supportsImages={
          runtimeModels().find((model) => model.id === sessionModel())
            ?.supportsImages
        }
        attachments={attachmentTracker.attachments()}
        onAttachFiles={attachFiles}
        onRemoveAttachment={(attachment) =>
          attachmentTracker.removeAttachment(attachment.id)
        }
        // Installed only while a queue row exists to land on: an installed
        // handler claims the keys (Up, and the shared plugin's other
        // leave-at-start keys), which must keep their defaults when there is
        // nowhere to go.
        onNavigateUp={
          queuedItems().length > 0 ? () => focusQueueBottom?.() : undefined
        }
        registerFocus={(focus) => {
          focusInput = focus;
        }}
        registerQuoteInsert={registerQuoteInsert}
        modelControl={
          <div class="flex min-w-0 items-center gap-1">
            {usage.meter()}
            <div class="min-w-0">
              <UnifiedModelSelector
                state={{
                  model:
                    changingModel(messages(), metadata()?.model ?? null) ??
                    sessionModel(),
                  selection: shownModelSelection(),
                  models: catalog(),
                  suggestedModels: catalog(),
                  effort: effort(),
                  effortValue: changingEffort(),
                  defaultEffortValue: defaultEffortValue(),
                  effortDisabled:
                    changingModel(messages(), metadata()?.model ?? null) !==
                    undefined,
                  speeds: speedOption()?.option.options.map(
                    (option) => option.value
                  ),
                  speedValue: speed(),
                  disabled:
                    loadFailed() ||
                    readOnly() ||
                    pending() ||
                    configuring() ||
                    changingEffort() !== undefined,
                  onModel: chooseModel,
                  onEffort: (choice) => {
                    if (
                      changingModel(messages(), metadata()?.model ?? null) !==
                      undefined
                    )
                      return;
                    const model = sessionModel();
                    if (model) return chooseModel(model, choice);
                  },
                  onSpeed: setPreferredSpeed,
                  onCloseAutoFocus: restoreInputFocus,
                }}
              />
            </div>
          </div>
        }
      />
    </>
  );
}
