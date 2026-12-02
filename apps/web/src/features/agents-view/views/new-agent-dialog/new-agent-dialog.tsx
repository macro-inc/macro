import { requestCreateAgent } from '@app/features/settings/agentSettingsState';
import { AgentInstructionsEditor } from '@app/features/settings/components/instructions-editor';
import {
  type AgentShare,
  agentDraftComplete,
  agentSaveParams,
  autoAcceptsPermissions,
  connectedHarnessesFor,
  harnessCodes,
  IN_MEMORY_HARNESS,
  preferredModelIdFor,
  slugAgentTag,
} from '@app/features/settings/core/agent-draft';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import {
  type AgentWithHarnessId,
  useCreateAgentMutation,
} from '@queries/agents/agents';
import { useUploadAgentAvatarMutation } from '@queries/agents/avatar';
import { useAgentModelsQuery } from '@queries/agents/models';
import { useCursorApiKeyStatusQuery } from '@queries/auth/cursor-api-key';
import { useRunnableHarnessesQuery } from '@queries/harnesses/harnesses';
import { useCurrentTeamQuery } from '@queries/team/teams';
import {
  Button,
  Card,
  Dialog,
  Dropdown,
  InputGroup,
  Panel,
  SingleSelectCheck,
  Tabs,
} from '@ui';
import { For, Show, untrack } from 'solid-js';
import { createStore } from 'solid-js/store';
import { NewAgentSettingRow } from '../../components/new-agent-dialog/setting-row';
import { PortraitColourSwatches } from '../../components/personified-agent/colour-swatches';
import { GeneratedPortrait } from '../../components/personified-agent/generated-portrait';
import { PortraitBanner } from '../../components/personified-agent/portrait-banner';
import { portraitImageFile } from '../../components/personified-agent/portrait-image';
import {
  type AgentLook,
  type AgentPortrait,
  PORTRAIT_BACKGROUNDS,
  type PortraitBackground,
  type PortraitColour,
  withLook,
} from '../../core/agent-portrait';
import {
  NEW_AGENT_RUNS,
  type NewAgentRuns,
  newAgentRunsHarness,
} from '../../core/new-agent';

const FORM_ID = 'new-agent-form';

type NewAgentDraft = {
  colour: PortraitColour;
  background: PortraitBackground;
  name: string;
  instructions: string;
  avatarUrl: string | undefined;
  runs: NewAgentRuns;
  share: AgentShare;
};

function colourName(colour: PortraitColour): string {
  if (colour === 'teal') return t('agentWork.colourTeal');
  if (colour === 'magenta') return t('agentWork.colourMagenta');
  if (colour === 'amber') return t('agentWork.colourAmber');
  if (colour === 'rose') return t('agentWork.colourRose');
  if (colour === 'slate') return t('agentWork.colourSlate');
  return t('agentWork.colourBlue');
}

function backgroundName(background: PortraitBackground): string {
  if (background === 'dunes') return t('agentWork.backgroundDunes');
  if (background === 'orbit') return t('agentWork.backgroundOrbit');
  return t('agentWork.backgroundWaves');
}

function runsLabel(runs: NewAgentRuns): string {
  if (runs === 'cursor') return t('agentWork.runsCursor');
  if (runs === 'machine') return t('agentWork.runsMachine');
  return t('agentWork.runsMacro');
}

function shareLabel(share: AgentShare): string {
  return share === 'Team' ? t('agentWork.whoTeam') : t('agentWork.whoOnlyYou');
}

/**
 * The short way to make an agent: a name, what it does, and four defaults on
 * one card. It saves through the agent editor's own rules and payload;
 * Advanced hands the draft to that editor for everything else.
 */
export function NewAgentDialog(props: {
  /** The portrait a new draft starts from; its colour and background can change. */
  initialPortrait: AgentPortrait;
  onClose: () => void;
  /** The full editor took over the draft and should now be shown. */
  onOpenEditor: () => void;
  /** The agent was made, with the look picked for its portrait. */
  onCreated: (agent: AgentWithHarnessId, look: AgentLook) => void;
}) {
  // Read once: the draft's starting look must not move while it is edited.
  const initialPortrait = untrack(() => props.initialPortrait);
  const [draft, setDraft] = createStore<NewAgentDraft>({
    colour: initialPortrait.palette.name,
    background: initialPortrait.background,
    name: '',
    instructions: '',
    avatarUrl: undefined,
    runs: 'macro',
    share: 'Private',
  });
  let form: HTMLFormElement | undefined;
  let avatarInput: HTMLInputElement | undefined;
  let nameInput: HTMLInputElement | undefined;
  const look = (): AgentLook => ({
    colour: draft.colour,
    background: draft.background,
  });
  const portrait = () => withLook(initialPortrait, look());

  const createAgent = useCreateAgentMutation();
  const uploadAvatar = useUploadAgentAvatarMutation();
  const busy = () => createAgent.isPending || uploadAvatar.isPending;

  const harnessesQuery = useRunnableHarnessesQuery();
  const cursorStatus = useCursorApiKeyStatusQuery();
  const teamQuery = useCurrentTeamQuery();
  const harnesses = () =>
    connectedHarnessesFor(
      cursorStatus.isSuccess ? cursorStatus.data.registered : false,
      harnessesQuery.isSuccess ? harnessesQuery.data : [],
      t('computers.stopped')
    );
  const harnessFor = (runs: NewAgentRuns) =>
    newAgentRunsHarness(runs, harnesses());
  const harness = () => harnessFor(draft.runs);
  const teamId = () =>
    teamQuery.isSuccess ? teamQuery.data?.team.id : undefined;

  // The model a new agent starts on is its runtime's own preferred one, as
  // in the editor; the editor is where another is picked.
  const models = useAgentModelsQuery(
    () => harness()?.target ?? IN_MEMORY_HARNESS.target
  );
  const defaultModel = () =>
    preferredModelIdFor(models.isSuccess ? models.data : undefined);

  const tag = () => slugAgentTag(draft.name);
  const runsUnavailable = (runs: NewAgentRuns) => {
    if (harnessFor(runs)) return undefined;
    return runs === 'cursor'
      ? t('agentWork.runsCursorUnavailable')
      : t('agentWork.runsMachineUnavailable');
  };

  const canCreate = () =>
    !busy() &&
    agentDraftComplete({
      name: draft.name,
      tag: tag(),
      harness: harness(),
      defaultModel: defaultModel(),
      channelMode: 'all',
      channelIds: [],
      mcp: { scope: 'owner_connections' },
      shareAllowed: draft.share === 'Private' || teamId() !== undefined,
    });

  const close = () => {
    if (!busy()) props.onClose();
  };

  // Without an uploaded picture the agent gets its generated face as its
  // own, so mentions, messages and comments show it too. If that fails the
  // agent is still made; the sidebar gives it the face on a later visit.
  const portraitAvatarUrl = async () => {
    const file = await portraitImageFile(portrait());
    if (file.isErr()) return undefined;
    try {
      return await uploadAvatar.mutateAsync(file.value);
    } catch {
      return undefined;
    }
  };

  const submit = async () => {
    if (!canCreate()) return;

    try {
      const avatarUrl = draft.avatarUrl ?? (await portraitAvatarUrl());
      const created = await createAgent.mutateAsync(
        agentSaveParams({
          avatarUrl,
          name: draft.name,
          tag: tag(),
          instructions: draft.instructions,
          harness: harness(),
          defaultModel: defaultModel(),
          channelMode: 'all',
          channelIds: [],
          mcp: { scope: 'owner_connections' },
          teamId: draft.share === 'Team' ? teamId() : undefined,
          autoAcceptPermissions: autoAcceptsPermissions(harness(), false),
          isCoding: harnessCodes(harness()),
        })
      );
      toast.success(t('agentWork.agentCreated'));
      props.onClose();
      props.onCreated(created, look());
    } catch {
      // The dialog stays open with everything typed.
      toast.failure(t('agentWork.agentCreateFailed'));
    }
  };

  const upload = async (file: File | undefined) => {
    if (!file || busy()) return;

    try {
      setDraft('avatarUrl', await uploadAvatar.mutateAsync(file));
    } catch (error) {
      toast.failure(
        error instanceof Error && error.message
          ? error.message
          : t('agentWork.avatarUploadFailed')
      );
    } finally {
      if (avatarInput) avatarInput.value = '';
    }
  };

  // Everything the full editor adds (model, approvals, channels, the @tag,
  // specific apps) starts from what is typed here.
  const openEditor = (apps: 'owner_connections' | 'selected') => {
    if (busy()) return;
    requestCreateAgent(harness()?.id ?? IN_MEMORY_HARNESS.id, {
      name: draft.name,
      instructions: draft.instructions,
      avatarUrl: draft.avatarUrl,
      share: draft.share,
      apps,
    });
    props.onOpenEditor();
  };

  const focusInstructions = () =>
    form
      ?.querySelector<HTMLElement>('[role="textbox"][aria-multiline]')
      ?.focus();

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      position="center"
      class="w-[min(536px,calc(100vw-16px))]"
      // The picture controls come first in the dialog, but typing starts at Name.
      onOpenAutoFocus={(event) => {
        event.preventDefault();
        nameInput?.focus();
      }}
      contentRef={(element) =>
        element.setAttribute('data-new-agent-dialog', '')
      }
    >
      <Panel depth={2} class="rounded-xl text-ink">
        <Panel.Header class="px-5 py-3">
          <Dialog.Title class="text-sm font-semibold">
            {t('agentWork.newAgent')}
          </Dialog.Title>
        </Panel.Header>
        <Panel.Body class="p-5">
          <form
            id={FORM_ID}
            ref={form}
            class="flex flex-col gap-5"
            onSubmit={(event) => {
              event.preventDefault();
              fireAndForget(submit(), 'new-agent-dialog');
            }}
          >
            <div class="flex flex-col">
              <PortraitBanner
                portrait={portrait()}
                class="h-[104px] w-full rounded-[18px]"
              />
              <div class="-mt-9 flex items-end justify-between gap-3 pl-5">
                <span class="relative block size-[76px] shrink-0 rounded-full ring-4 ring-(--color-panel)">
                  <span class="block size-full overflow-hidden rounded-full bg-surface-2">
                    <Show
                      when={draft.avatarUrl}
                      fallback={
                        <GeneratedPortrait
                          portrait={portrait()}
                          class="size-full"
                        />
                      }
                    >
                      {(url) => (
                        <img
                          src={url()}
                          alt=""
                          class="size-full object-cover"
                        />
                      )}
                    </Show>
                  </span>
                  <Button
                    variant="secondary"
                    size="icon-xs"
                    class="absolute -right-1 -bottom-1 rounded-full"
                    aria-label={t('agentWork.uploadAvatar')}
                    tooltip={t('agentWork.uploadAvatar')}
                    disabled={busy()}
                    onClick={() => avatarInput?.click()}
                  >
                    <PencilIcon class="size-3" />
                  </Button>
                  <input
                    ref={avatarInput}
                    type="file"
                    accept="image/*"
                    class="hidden"
                    disabled={busy()}
                    onChange={(event) =>
                      fireAndForget(
                        upload(event.currentTarget.files?.[0]),
                        'new-agent-dialog'
                      )
                    }
                  />
                </span>
                <div class="flex min-w-0 flex-wrap items-center justify-end gap-3">
                  <PortraitColourSwatches
                    label={t('agentWork.portraitColour')}
                    value={draft.colour}
                    nameOf={colourName}
                    disabled={busy()}
                    onChange={(colour) => setDraft('colour', colour)}
                  />
                  <Tabs
                    aria-label={t('agentWork.portraitBackground')}
                    size="sm"
                    options={PORTRAIT_BACKGROUNDS.map((background) => ({
                      value: background,
                      label: backgroundName(background),
                    }))}
                    value={draft.background}
                    onChange={(background) =>
                      setDraft('background', background)
                    }
                  />
                </div>
              </div>
            </div>

            <div class="flex flex-col gap-1.5">
              <label for="new-agent-name" class="text-xs font-medium text-ink">
                {t('agentWork.newAgentName')}
              </label>
              <InputGroup>
                <InputGroup.Input
                  id="new-agent-name"
                  ref={nameInput}
                  aria-required="true"
                  aria-invalid={draft.name.trim() && !tag() ? true : undefined}
                  aria-describedby={
                    draft.name.trim() && !tag()
                      ? 'new-agent-name-error'
                      : undefined
                  }
                  autocomplete="off"
                  placeholder={t('agentWork.newAgentNamePlaceholder')}
                  value={draft.name}
                  disabled={createAgent.isPending}
                  onInput={(event) =>
                    setDraft('name', event.currentTarget.value)
                  }
                  onKeyDown={(event) => {
                    // Enter moves on to what the agent does before it can save.
                    if (event.key !== 'Enter' || draft.instructions.trim())
                      return;
                    event.preventDefault();
                    focusInstructions();
                  }}
                />
                {/* How the agent will be mentioned, as the name is typed. */}
                <Show when={tag()}>
                  <InputGroup.Addon
                    align="inline-end"
                    class="max-w-[45%] text-ink-muted"
                    data-new-agent-mention=""
                  >
                    <span class="truncate">@{tag()}</span>
                  </InputGroup.Addon>
                </Show>
              </InputGroup>
              {/* A name with nothing mentionable in it cannot be saved here. */}
              <Show when={draft.name.trim() && !tag()}>
                <p id="new-agent-name-error" class="text-xs text-ink-muted">
                  {t('agentWork.newAgentTagMissing')}
                </p>
              </Show>
            </div>

            <div class="flex flex-col gap-1.5">
              <span class="text-xs font-medium text-ink">
                {t('agentWork.newAgentWhatItDoes')}
              </span>
              <AgentInstructionsEditor
                markdown={draft.instructions}
                onChange={(markdown) => setDraft('instructions', markdown)}
                disabled={createAgent.isPending}
                label={t('agentWork.newAgentWhatItDoes')}
                compact
                class="rounded-lg border border-edge-muted bg-input px-3 py-2.5 focus-within:border-accent"
                placeholder={t('agentWork.newAgentWhatItDoesPlaceholder')}
              />
            </div>

            <Card
              variant="filled"
              class="divide-y divide-edge-muted overflow-hidden"
            >
              <Dropdown placement="bottom-end">
                <Dropdown.Trigger
                  as={NewAgentSettingRow}
                  label={t('agentWork.newAgentRuns')}
                  value={runsLabel(draft.runs)}
                  disabled={busy()}
                />
                <Dropdown.Content class="min-w-56 max-w-80">
                  <Dropdown.Group>
                    <For each={NEW_AGENT_RUNS}>
                      {(runs) => (
                        <Dropdown.Item
                          disabledReason={runsUnavailable(runs)}
                          onSelect={() => setDraft('runs', runs)}
                        >
                          <span class="min-w-0 flex-1 truncate">
                            {runsLabel(runs)}
                          </span>
                          <SingleSelectCheck active={draft.runs === runs} />
                        </Dropdown.Item>
                      )}
                    </For>
                  </Dropdown.Group>
                </Dropdown.Content>
              </Dropdown>

              <Dropdown placement="bottom-end">
                <Dropdown.Trigger
                  as={NewAgentSettingRow}
                  label={t('agentWork.newAgentWho')}
                  value={shareLabel(draft.share)}
                  disabled={busy()}
                />
                <Dropdown.Content class="min-w-56 max-w-80">
                  <Dropdown.Group>
                    <Dropdown.Item
                      onSelect={() => setDraft('share', 'Private')}
                    >
                      <span class="min-w-0 flex-1 truncate">
                        {shareLabel('Private')}
                      </span>
                      <SingleSelectCheck active={draft.share === 'Private'} />
                    </Dropdown.Item>
                    <Dropdown.Item
                      disabledReason={
                        teamId() === undefined
                          ? t('agentWork.whoTeamUnavailable')
                          : undefined
                      }
                      onSelect={() => setDraft('share', 'Team')}
                    >
                      <span class="min-w-0 flex-1 truncate">
                        {shareLabel('Team')}
                      </span>
                      <SingleSelectCheck active={draft.share === 'Team'} />
                    </Dropdown.Item>
                  </Dropdown.Group>
                </Dropdown.Content>
              </Dropdown>

              <Dropdown placement="bottom-end">
                <Dropdown.Trigger
                  as={NewAgentSettingRow}
                  label={t('agentWork.newAgentApps')}
                  value={t('agentWork.appsConnected')}
                  disabled={busy()}
                />
                <Dropdown.Content class="min-w-56 max-w-80">
                  <Dropdown.Group>
                    <Dropdown.Item>
                      <span class="min-w-0 flex-1 truncate">
                        {t('agentWork.appsConnected')}
                      </span>
                      <SingleSelectCheck active />
                    </Dropdown.Item>
                    {/* The app picker lives in the full editor. */}
                    <Dropdown.Item onSelect={() => openEditor('selected')}>
                      <span class="min-w-0 flex-1 truncate">
                        {t('agentWork.appsSpecific')}
                      </span>
                    </Dropdown.Item>
                  </Dropdown.Group>
                </Dropdown.Content>
              </Dropdown>

              <NewAgentSettingRow
                label={t('agentWork.newAgentAdvanced')}
                value={t('agentWork.newAgentAdvancedValue')}
                disabled={busy()}
                onClick={() => openEditor('owner_connections')}
              />
            </Card>
          </form>
        </Panel.Body>
        <Panel.Footer class="justify-end gap-2 px-5 py-3">
          <Button
            type="button"
            variant="secondary"
            size="sm"
            disabled={busy()}
            onClick={close}
          >
            {t('common.cancel')}
          </Button>
          <Button
            type="submit"
            form={FORM_ID}
            variant="primary"
            size="sm"
            disabled={!canCreate()}
          >
            {t('agentWork.createAgent')}
          </Button>
        </Panel.Footer>
      </Panel>
    </Dialog>
  );
}
