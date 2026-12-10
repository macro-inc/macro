import {
  type BundledRuntime,
  machineSetupRoute,
} from '@app/features/local-runtime/core/setup';
import { useBundledRuntime } from '@app/features/local-runtime/queries/bundled-runtime';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { ThrownResultError } from '@core/util/result';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import {
  useApproveHarnessPairingMutation,
  useHarnessPairingQuery,
} from '@queries/harnesses/harnesses';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { Button, Checkbox } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  type Accessor,
  createEffect,
  createSignal,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import {
  RuntimeSetupSteps,
  type ThisComputerSetup,
} from './components/runtime-setup-steps';
import { ChoiceRow, SettingsPage, SettingsSurface } from './primitives';

const PAIRING_ERROR_FALLBACK =
  'This pairing code is invalid, expired, or already claimed.';

type HarnessShare = 'Private' | 'Team';

function failureMessage(error: unknown, fallback: string): string {
  return (error instanceof ThrownResultError && error.message) || fallback;
}

function expiresInMinutes(expiresAt: string): number {
  return Math.max(
    0,
    Math.round((new Date(expiresAt).getTime() - Date.now()) / 60_000)
  );
}

/**
 * Page that walks the user through approving a macrod pairing request:
 * enter the printed code, review the request, and approve it as a private or
 * team runtime.
 */
export function RuntimePairingPage(props: {
  initialCode?: string;
  /** Leave the page; with this computer's runtime when it set that up. */
  onClose: (harnessId?: string) => void;
  /**
   * Whether setting up this computer also makes an agent; off from the agent
   * editor, which binds the agent it is editing to the runtime instead.
   */
  createsAgent?: boolean;
  /** Overrides for tests: the bundled-runtime probe and this computer's setup. */
  bundled?: Accessor<BundledRuntime>;
  thisComputer?: (setup: ThisComputerSetup) => JSX.Element;
}) {
  // Leaving from this computer's setup hands back the runtime it connected.
  const close = () =>
    props.onClose(pairingFormShown() ? undefined : thisComputerHarness());
  const [codeInput, setCodeInput] = createSignal(props.initialCode ?? '');
  const [committedCode, setCommittedCode] = createSignal<string | undefined>(
    props.initialCode || undefined
  );
  const [allowPermissionBypass, setAllowPermissionBypass] = createSignal(false);
  const [approved, setApproved] = createSignal(false);
  const [approveError, setApproveError] = createSignal<string>();
  const [name, setName] = createSignal('');
  const [nameEdited, setNameEdited] = createSignal(false);
  const [share, setShare] = createSignal<HarnessShare>('Private');

  // On the desktop app with its bundled macrod, this computer sets up in
  // place; the pairing-code form is for another machine.
  const bundled = props.bundled ?? useBundledRuntime();
  const [otherMachine, setOtherMachine] = createSignal(false);
  /** This computer's runtime, once the in-place setup connected it. */
  const [thisComputerHarness, setThisComputerHarness] = createSignal<string>();
  const pairingFormShown = () =>
    machineSetupRoute(bundled(), otherMachine()) === 'install';

  const pairingQuery = useHarnessPairingQuery(committedCode);
  const approveMutation = useApproveHarnessPairingMutation();
  const currentTeamQuery = useCurrentTeamQuery();
  const currentTeamId = () =>
    currentTeamQuery.isSuccess ? currentTeamQuery.data?.team.id : undefined;
  const canShareWithTeam = () => currentTeamId() !== undefined;
  const pairingData = () =>
    pairingQuery.isSuccess ? pairingQuery.data : undefined;

  createEffect(() => {
    const pairing = pairingData();
    if (!pairing) return;
    if (!nameEdited()) setName(pairing.requested_name);
  });

  const lookupError = () =>
    committedCode() !== undefined && pairingQuery.isError
      ? failureMessage(pairingQuery.error, PAIRING_ERROR_FALLBACK)
      : undefined;
  const errorMessage = () => approveError() ?? lookupError();

  const lookUp = () => {
    const code = codeInput().trim().toUpperCase();
    if (code.length === 0) return;
    setCodeInput(code);
    setCommittedCode(code);
  };

  const tryAnotherCode = () => {
    setCommittedCode(undefined);
    setApproveError(undefined);
    setNameEdited(false);
    setName('');
    setShare('Private');
    setAllowPermissionBypass(false);
  };

  const canApprove = () =>
    !approveMutation.isPending &&
    name().trim().length > 0 &&
    (share() === 'Private' || canShareWithTeam());

  const approve = async () => {
    const pairing = pairingData();
    if (!pairing || !canApprove()) return;

    setApproveError(undefined);
    try {
      await approveMutation.mutateAsync({
        code: pairing.code,
        allowPermissionBypass: allowPermissionBypass(),
        name: name().trim(),
        teamId: share() === 'Team' ? currentTeamId() : undefined,
      });
      setApproved(true);
      toast.success('Machine connected');
    } catch (error) {
      setApproveError(failureMessage(error, PAIRING_ERROR_FALLBACK));
    }
  };

  return (
    <SettingsPage
      title={approved() ? 'Machine connected' : 'New machine'}
      showTitleInSheet
      description="Connect an agent running on your own machine."
      actions={
        <Button
          variant="ghost"
          size="sm"
          disabled={approveMutation.isPending}
          onClick={close}
        >
          <ArrowLeftIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
          Back
        </Button>
      }
    >
      <section aria-label="New machine">
        <SettingsSurface class="@container p-6">
          <Switch>
            <Match when={approved()}>
              <p class="text-sm leading-5 text-ink-muted">
                Machine connected. macrod will finish pairing automatically.
              </p>
            </Match>

            <Match when={errorMessage()}>
              {(message) => (
                <div class="flex flex-col gap-3">
                  <p class="text-sm leading-5 text-negative">{message()}</p>
                  <div>
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      onClick={tryAnotherCode}
                    >
                      Try another code
                    </Button>
                  </div>
                </div>
              )}
            </Match>

            <Match when={pairingData()}>
              {(pairing) => (
                <div class="flex flex-col gap-4">
                  <div class="flex flex-col gap-1.5">
                    <div class="rounded-lg border border-edge-muted bg-ink/[0.025] px-3 py-3 text-center font-mono text-2xl tracking-[0.2em] text-ink">
                      {pairing().code}
                    </div>
                    <p class="text-xs text-ink-muted">
                      Confirm this matches the code macrod printed.
                    </p>
                  </div>

                  <div class="flex flex-col gap-0.5 text-xs text-ink-muted">
                    <span>
                      Requested name:{' '}
                      <span class="text-ink">{pairing().requested_name}</span>
                    </span>
                    <Show when={pairing().host}>
                      {(host) => (
                        <span>
                          Host: <span class="text-ink">{host()}</span>
                        </span>
                      )}
                    </Show>
                    <span>
                      Expires in {expiresInMinutes(pairing().expires_at)}{' '}
                      minutes
                    </span>
                  </div>

                  <label class="flex flex-col gap-1.5">
                    <span class="text-xs font-medium text-ink">Name</span>
                    <input
                      class="settings-input w-full"
                      value={name()}
                      onInput={(event) => {
                        setNameEdited(true);
                        setName(event.currentTarget.value);
                      }}
                    />
                  </label>

                  <fieldset class="grid grid-cols-1 gap-2 @min-[440px]:grid-cols-2">
                    <legend class="sr-only">Share</legend>
                    <ChoiceRow
                      name="harness-share"
                      value="private"
                      checked={share() === 'Private'}
                      title="Private"
                      description="Only you can run agents on this machine."
                      onChange={() => setShare('Private')}
                    />
                    <ChoiceRow
                      name="harness-share"
                      value="team"
                      checked={share() === 'Team'}
                      title="Team"
                      description={
                        canShareWithTeam()
                          ? 'Your team can run agents on this machine.'
                          : 'Create or join a team before sharing machines.'
                      }
                      disabled={!canShareWithTeam()}
                      onChange={() => setShare('Team')}
                    />
                  </fieldset>
                  <div class="flex flex-col gap-2">
                    <Checkbox
                      class="flex items-center gap-3 text-sm"
                      checked={allowPermissionBypass()}
                      onChange={setAllowPermissionBypass}
                    >
                      <Checkbox.Control />
                      <Checkbox.Label>
                        Allow bypassing permission requests
                      </Checkbox.Label>
                    </Checkbox>
                    <p class="text-xs text-ink-muted">
                      When off, every agent on this machine must ask for
                      permission. You can change this later in Machines.
                    </p>
                    <Show when={allowPermissionBypass()}>
                      <p class="text-xs text-negative" role="alert">
                        Agents can run commands and edit files on this machine
                        without approval. Only enable this if you trust everyone
                        who can create agents on this machine.
                      </p>
                    </Show>
                  </div>
                </div>
              )}
            </Match>

            <Match when={committedCode()}>
              <Skeleton.Root label="Looking up pairing code">
                <Skeleton.Text lines={2} size="sm" widths={['1/2', '1/3']} />
              </Skeleton.Root>
            </Match>

            <Match when>
              <RuntimeSetupSteps
                bundled={bundled()}
                otherMachine={otherMachine()}
                onOtherMachine={setOtherMachine}
                createsAgent={props.createsAgent}
                onConnected={setThisComputerHarness}
                thisComputer={props.thisComputer}
              >
                <div class="flex flex-col gap-1.5">
                  <label
                    for="harness-pairing-code"
                    class="text-xs font-medium text-ink"
                  >
                    Pairing code
                  </label>
                  <div class="flex min-w-0 items-center gap-2 rounded-lg border border-edge-muted bg-ink/[0.025] px-3 py-2">
                    <input
                      id="harness-pairing-code"
                      autocomplete="off"
                      aria-describedby="harness-pairing-code-help"
                      spellcheck={false}
                      class="min-w-0 flex-1 bg-transparent font-mono text-sm uppercase tracking-widest text-ink outline-none"
                      placeholder="KX7M-4QHD"
                      value={codeInput()}
                      onInput={(event) =>
                        setCodeInput(event.currentTarget.value.toUpperCase())
                      }
                      onKeyDown={(event) => {
                        if (event.key === 'Enter') lookUp();
                      }}
                    />
                  </div>
                  <p
                    id="harness-pairing-code-help"
                    class="text-xs text-ink-extra-muted"
                  >
                    Already configured? Press <kbd>p</kbd> in macrod to get a
                    new code.
                  </p>
                </div>
              </RuntimeSetupSteps>
            </Match>
          </Switch>
          <div class="mt-6 flex justify-end gap-2 border-t border-edge-muted pt-4">
            <Switch>
              <Match when={approved()}>
                <Button
                  type="button"
                  variant="primary"
                  size="sm"
                  onClick={close}
                >
                  Done
                </Button>
              </Match>
              <Match when={errorMessage()}>
                <Button type="button" variant="ghost" size="sm" onClick={close}>
                  Close
                </Button>
              </Match>
              <Match when={pairingData()}>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  disabled={approveMutation.isPending}
                  onClick={close}
                >
                  Cancel
                </Button>
                <Button
                  type="button"
                  variant="primary"
                  size="sm"
                  disabled={!canApprove()}
                  onClick={() => fireAndForget(approve(), 'runtime-pairing')}
                >
                  {approveMutation.isPending ? 'Approving…' : 'Approve'}
                </Button>
              </Match>
              <Match when={committedCode()}>
                <Button type="button" variant="ghost" size="sm" onClick={close}>
                  Cancel
                </Button>
              </Match>
              <Match when={!pairingFormShown()}>
                <Button type="button" variant="ghost" size="sm" onClick={close}>
                  {t('localRuntime.close')}
                </Button>
              </Match>
              <Match when>
                <Button type="button" variant="ghost" size="sm" onClick={close}>
                  Cancel
                </Button>
                <Button
                  type="button"
                  variant="primary"
                  size="sm"
                  disabled={codeInput().trim().length === 0}
                  onClick={lookUp}
                >
                  Look up
                </Button>
              </Match>
            </Switch>
          </div>
        </SettingsSurface>
      </section>
    </SettingsPage>
  );
}
