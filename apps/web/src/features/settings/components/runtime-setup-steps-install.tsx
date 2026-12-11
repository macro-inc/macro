import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Button, CopyButton, cn, type TabOption, Tabs, TextField } from '@ui';
import { createMemo, createSignal, createUniqueId, type JSX } from 'solid-js';
import {
  buildRuntimeSetupPrompt,
  detectSetupTargetOs,
  resolveInstallMethod,
  type SetupInstallMethod,
  type SetupTargetOs,
} from '../core/runtime-setup-prompt';

/** One numbered step in a connection guide; steps share a connecting rail. */
export function SetupStep(props: {
  number: number;
  title: string;
  children: JSX.Element;
}) {
  return (
    <li class="relative grid grid-cols-[1.75rem_minmax(0,1fr)] gap-3 pb-7 last:pb-0 before:absolute before:top-9 before:bottom-2 before:left-[13px] before:w-px before:bg-edge-muted last:before:hidden">
      <span
        aria-hidden="true"
        class="flex size-7 items-center justify-center rounded-full border border-edge-muted text-xs font-medium text-ink-muted"
      >
        {props.number}
      </span>
      <div class="min-w-0 pt-0.5">
        <h2 class="text-sm font-medium text-ink">{props.title}</h2>
        <div class="mt-2 flex flex-col gap-3 text-sm leading-relaxed text-ink-muted">
          {props.children}
        </div>
      </div>
    </li>
  );
}

/** An external link out of a setup step, e.g. to download or a dashboard. */
export function SetupLink(props: { href: string; children: JSX.Element }) {
  return (
    <a
      href={props.href}
      target="_blank"
      rel="noopener noreferrer"
      class="inline-flex w-fit items-center gap-1.5 rounded-lg border border-edge-muted px-3 py-2 text-xs font-medium text-ink hover:bg-ink/5 focus-visible:outline-accent"
    >
      {props.children} <ArrowUpRightIcon aria-hidden="true" class="size-3.5" />
    </a>
  );
}

/** The bordered box around a guide's input, matching the pairing-code field. */
export function SetupField(props: { class?: string; children: JSX.Element }) {
  return (
    <div
      class={cn(
        'flex min-w-0 items-center gap-2 rounded-lg border border-edge-muted bg-ink/[0.025] px-3 py-2 transition-colors focus-within:border-accent',
        props.class
      )}
    >
      {props.children}
    </div>
  );
}

const INSTALL_SCRIPT_BASE =
  'https://github.com/macro-inc/macro/releases/latest/download';

const OS_OPTIONS: readonly TabOption<SetupTargetOs>[] = [
  { value: 'macos', label: 'macOS' },
  { value: 'linux', label: 'Linux' },
  { value: 'windows', label: 'Windows' },
];

/** A shell command to type, behind its prompt; long commands wrap. */
function SetupCommand(props: { prompt: string; command: string }) {
  return (
    <div class="flex gap-2 rounded-lg border border-edge-muted bg-ink/[0.025] px-3 py-2 font-mono text-sm text-ink">
      <span aria-hidden="true" class="select-none text-ink-extra-muted">
        {props.prompt}
      </span>
      <code class="min-w-0 [overflow-wrap:anywhere]">{props.command}</code>
    </div>
  );
}

async function writePromptToClipboard(text: string): Promise<boolean> {
  if (typeof navigator === 'undefined' || !navigator.clipboard?.writeText) {
    toast.failure(t('localRuntime.copyPromptFailed'));
    return false;
  }
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    toast.failure(t('localRuntime.copyPromptFailed'));
    return false;
  }
}

/**
 * Copyable prompt that lets a local coding agent install macrod, configure its
 * background service, pair the machine, configure MCP + /macro-rc, and link
 * the live session back to Macro.
 */
function AgentSetupPromptCard() {
  const [targetOs, setTargetOs] = createSignal<SetupTargetOs>(
    detectSetupTargetOs(
      typeof navigator === 'undefined' ? '' : navigator.userAgent
    )
  );
  const [installMethod, setInstallMethod] =
    createSignal<SetupInstallMethod>('installer');
  const [customInstructions, setCustomInstructions] = createSignal('');
  const [previewExpanded, setPreviewExpanded] = createSignal(false);
  const previewId = createUniqueId();

  const isWindows = createMemo(() => targetOs() === 'windows');
  const effectiveMethod = createMemo(() =>
    resolveInstallMethod(targetOs(), installMethod())
  );
  const methodOptions = createMemo(
    (): readonly TabOption<SetupInstallMethod>[] => {
      const windows = isWindows();
      return [
        { value: 'installer', label: t('localRuntime.promptMethodInstaller') },
        {
          value: 'nix',
          label: t('localRuntime.promptMethodNix'),
          disabled: windows,
          tooltip: windows
            ? t('localRuntime.promptMethodNixUnavailable')
            : undefined,
        },
      ];
    }
  );
  const prompt = createMemo(() =>
    buildRuntimeSetupPrompt({
      os: targetOs(),
      installMethod: effectiveMethod(),
      customInstructions: customInstructions(),
    })
  );

  const handleOsChange = (nextOs: SetupTargetOs) => {
    setTargetOs(nextOs);
    if (nextOs === 'windows' && installMethod() === 'nix') {
      setInstallMethod('installer');
    }
  };

  return (
    <section
      aria-label={t('localRuntime.agentSetupTitle')}
      class="flex min-w-0 flex-col gap-4 rounded-xl border border-edge-muted bg-ink/[0.02] p-3.5 sm:p-4"
    >
      <div class="flex flex-wrap items-start justify-between gap-3">
        <div class="min-w-0 flex-1 basis-52">
          <div class="flex items-center gap-1.5">
            <SparkleIcon
              aria-hidden="true"
              class="size-4 shrink-0 text-ink-muted"
            />
            <h2 class="text-sm font-medium text-ink">
              {t('localRuntime.agentSetupTitle')}
            </h2>
          </div>
          <p class="mt-1 text-sm leading-relaxed text-ink-muted">
            {t('localRuntime.agentSetupDescription')}
          </p>
        </div>
        <CopyButton
          type="button"
          variant="secondary"
          size="sm"
          icon={<CopyIcon class="size-3.5" />}
          copiedTooltip={t('localRuntime.promptCopied')}
          onClick={() => writePromptToClipboard(prompt())}
        >
          {t('localRuntime.copyPrompt')}
        </CopyButton>
      </div>

      <div class="flex flex-wrap items-start gap-x-5 gap-y-3">
        <div class="flex min-w-0 flex-col gap-1.5">
          <span class="text-xs font-medium text-ink">
            {t('localRuntime.promptPlatformLabel')}
          </span>
          <Tabs
            aria-label={t('localRuntime.promptPlatformLabel')}
            size="sm"
            touch="grouped"
            options={OS_OPTIONS}
            value={targetOs()}
            onChange={handleOsChange}
          />
        </div>
        <div class="flex min-w-0 flex-col gap-1.5">
          <span class="text-xs font-medium text-ink">
            {t('localRuntime.promptMethodLabel')}
          </span>
          <Tabs
            aria-label={t('localRuntime.promptMethodLabel')}
            size="sm"
            touch="grouped"
            options={methodOptions()}
            value={effectiveMethod()}
            onChange={setInstallMethod}
          />
        </div>
      </div>

      <TextField value={customInstructions()} onChange={setCustomInstructions}>
        <TextField.Label class="text-xs font-medium text-ink">
          {t('localRuntime.promptInstructionsLabel')}
        </TextField.Label>
        <TextField.Input
          size="md"
          maxLength={500}
          placeholder={t('localRuntime.promptInstructionsPlaceholder')}
        />
        <TextField.Description class="text-xs text-ink-extra-muted">
          {t('localRuntime.promptInstructionsHint')}
        </TextField.Description>
      </TextField>

      <div class="flex min-w-0 flex-col gap-1.5">
        <div class="flex items-center justify-between gap-2">
          <span class="text-xs font-medium text-ink-muted">
            {t('localRuntime.promptPreviewLabel')}
          </span>
          <Button
            type="button"
            variant="ghost"
            size="xs"
            aria-controls={previewId}
            aria-expanded={previewExpanded()}
            onClick={() => setPreviewExpanded((open) => !open)}
          >
            {previewExpanded()
              ? t('localRuntime.collapsePrompt')
              : t('localRuntime.expandPrompt')}
            <CaretDownIcon
              aria-hidden="true"
              class={cn(
                'size-3 transition-transform motion-reduce:transition-none',
                previewExpanded() && 'rotate-180'
              )}
            />
          </Button>
        </div>
        <div class="min-w-0 max-w-full overflow-hidden rounded-lg border border-edge-muted bg-ink/[0.025]">
          <pre
            id={previewId}
            aria-label={t('localRuntime.promptPreviewLabel')}
            class={cn(
              'm-0 min-w-0 max-w-full overflow-x-hidden px-3 py-2.5 font-mono text-xs leading-relaxed whitespace-pre-wrap text-ink [overflow-wrap:anywhere]',
              previewExpanded()
                ? 'overflow-y-visible'
                : 'max-h-52 overflow-y-auto pb-6 [mask-image:linear-gradient(to_bottom,#000_calc(100%-32px),transparent)]'
            )}
          >
            <code>{prompt()}</code>
          </pre>
        </div>
      </div>
    </section>
  );
}

/**
 * Agent-driven "Copy prompt" card paired with the manual installation steps
 * surrounding the live pairing-code form.
 */
export function InstallSteps(props: { children: JSX.Element }) {
  return (
    <div class="flex min-w-0 flex-col gap-6">
      <AgentSetupPromptCard />
      <div class="flex items-center gap-3">
        <div aria-hidden="true" class="h-px flex-1 bg-edge-muted" />
        <span class="text-xs font-medium text-ink-extra-muted">
          {t('localRuntime.orSetUpManually')}
        </span>
        <div aria-hidden="true" class="h-px flex-1 bg-edge-muted" />
      </div>
      <ol aria-label="Machine setup steps" class="list-none">
        <SetupStep number={1} title="Install macrod">
          <p>On macOS or Linux, run in a terminal:</p>
          <SetupCommand
            prompt="$"
            command={`curl -fsSL ${INSTALL_SCRIPT_BASE}/macrod-install.sh | sh`}
          />
          <p>On Windows, run in PowerShell:</p>
          <SetupCommand
            prompt=">"
            command={`irm ${INSTALL_SCRIPT_BASE}/macrod-install.ps1 | iex`}
          />
          <p>Run it again later to update macrod.</p>
        </SetupStep>
        <SetupStep number={2} title="Run macrod">
          <p>
            Open a terminal in the folder where macrod should keep its
            configuration and run:
          </p>
          <SetupCommand prompt="$" command="macrod" />
          <p>
            Choose your agent, workspace, and access in Quickstart, then select{' '}
            <span class="font-medium text-ink">Create and pair</span>. Keep
            macrod running.
          </p>
        </SetupStep>
        <SetupStep number={3} title="Enter your pairing code">
          <p>
            Enter the device code from your terminal to review and connect this
            machine.
          </p>
          {props.children}
        </SetupStep>
      </ol>
    </div>
  );
}
