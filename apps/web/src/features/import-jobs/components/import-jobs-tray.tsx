import { t } from '@app/lib/i18n';
import IconAsana from '@icon/import/asana.svg';
import { ClickUpIcon } from '@icon/import/clickup-icon';
import IconGoogleDrive from '@icon/import/google-drive.svg';
import IconHubSpot from '@icon/import/hubspot.svg';
import IconJira from '@icon/import/jira.svg';
import IconNotion from '@icon/import/notion.svg';
import IconLinear from '@icon/mcp-linear.svg';
import IconSlack from '@icon/slack-color.svg';
import IconAddressBook from '@icon/system/regular/address-book.svg';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import CaretUp from '@icon/system/regular/caret-up.svg';
import X from '@icon/system/regular/x.svg';
import type { ImportSource, RunErrorKind } from '@service-cognition/import';
import { Button, cn, Item, ProgressRing, Surface } from '@ui';
import { type Component, Index, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match, P } from 'ts-pattern';
import {
  type ImportJob,
  type ImportJobPhase,
  phaseFraction,
} from '../core/import-job';

type SourceDisplay = {
  name: string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
};

// Product names, not translated.
const SOURCES: Record<ImportSource, SourceDisplay> = {
  notion: { name: 'Notion', icon: IconNotion },
  linear: { name: 'Linear', icon: IconLinear },
  jira: { name: 'Jira', icon: IconJira },
  slack: { name: 'Slack', icon: IconSlack },
  hubspot: { name: 'HubSpot', icon: IconHubSpot },
  attio: { name: 'Attio', icon: IconAddressBook },
  asana: { name: 'Asana', icon: IconAsana },
  clickup: { name: 'ClickUp', icon: ClickUpIcon },
  google_drive: { name: 'Google Drive', icon: IconGoogleDrive },
};

function phaseLabel(source: ImportSource, phase: ImportJobPhase): string {
  return match(phase)
    .with({ kind: 'scanning' }, ({ found }) =>
      match(source)
        .with('notion', () => t('importJobs.scanningPages', { count: found }))
        .with('linear', 'jira', 'clickup', () =>
          t('importJobs.scanningIssues', { count: found })
        )
        .with('asana', () => t('importJobs.scanningTasks', { count: found }))
        .with('hubspot', 'attio', () =>
          t('importJobs.scanningRecords', { count: found })
        )
        .with('google_drive', () =>
          t('importJobs.scanningFiles', { count: found })
        )
        .with('slack', () => t('importJobs.findingChannels'))
        .exhaustive()
    )
    .with({ kind: 'deciding' }, ({ remaining }) =>
      t('importJobs.deciding', { count: remaining })
    )
    .with({ kind: 'awaitingApproval' }, () => t('importJobs.awaitingApproval'))
    .with({ kind: 'choosingChannels' }, () => t('importJobs.choosingChannels'))
    .with({ kind: 'importing' }, ({ done, total }) =>
      t('importJobs.importing', { done, count: total })
    )
    .with({ kind: 'importingChannels' }, ({ channels }) =>
      t('importJobs.importingChannels', { count: channels })
    )
    .with({ kind: 'completed' }, ({ outcome }) =>
      match(outcome)
        .with({ kind: 'all' }, () => t('importJobs.completed'))
        .with({ kind: 'nothing' }, () => t('importJobs.completedNothing'))
        .with({ kind: 'some', problems: null }, () =>
          t('importJobs.completedPartly')
        )
        .with({ kind: 'some', problems: P.number }, ({ problems }) =>
          t('importJobs.completedWithProblems', { count: problems })
        )
        .exhaustive()
    )
    .with({ kind: 'failed' }, ({ errorKind }) => failedLabel(source, errorKind))
    .with({ kind: 'cancelled' }, () => t('importJobs.cancelled'))
    .exhaustive();
}

/** Why a run failed, from its kind; never the server's raw error. */
function failedLabel(
  source: ImportSource,
  errorKind: RunErrorKind | null
): string {
  const name = SOURCES[source].name;
  return match(errorKind)
    .with('access_lost', () =>
      t('importJobs.failedAccessLost', { source: name })
    )
    .with('connection_unavailable', () =>
      t('importJobs.failedConnectionUnavailable', { source: name })
    )
    .with('not_connected', () =>
      t('importJobs.failedNotConnected', { source: name })
    )
    .with('not_found', () => t('importJobs.failedNotFound', { source: name }))
    .with('forbidden', () => t('importJobs.failedForbidden', { source: name }))
    .with('rate_limited', () =>
      t('importJobs.failedRateLimited', { source: name })
    )
    .with('project_quota', () =>
      t('importJobs.failedProjectQuota', { source: name })
    )
    .with('unreachable', () =>
      t('importJobs.failedUnreachable', { source: name })
    )
    .with('usage_refused', () => t('importJobs.failedUsageRefused'))
    .with('interrupted', () => t('importJobs.failedInterrupted'))
    .with('internal', null, () => t('importJobs.failed'))
    .exhaustive();
}

/** Done over total across the jobs whose progress is measured. */
function overallFraction(jobs: readonly ImportJob[]): number | null {
  const moving = jobs.filter((job) => !job.dismissable);
  const fractions = moving.map((job) => phaseFraction(job.phase));
  if (moving.length === 0) return 1;
  if (fractions.some((fraction) => fraction === null)) return null;

  const sum = fractions.reduce<number>(
    (total, fraction) => total + (fraction ?? 0),
    0
  );
  return sum / fractions.length;
}

/** What a failed job offers: reconnecting a lost connection, or its review. */
function failedAction(job: ImportJob): 'reconnect' | 'details' | null {
  if (job.phase.kind !== 'failed') return null;
  const lost =
    job.phase.errorKind === 'access_lost' ||
    job.phase.errorKind === 'connection_unavailable';
  if (lost && job.source !== 'slack') return 'reconnect';
  return job.sessionId ? 'details' : null;
}

/**
 * Keeps a mouse press on a row's Dismiss from taking the keyboard: the row
 * goes away under it, and focus would fall to the page.
 */
const keepKeyboard = (event: MouseEvent) => event.preventDefault();

function ImportJobRow(props: {
  job: ImportJob;
  onOpen: (job: ImportJob) => void;
  onDismiss: (job: ImportJob) => void;
  onReconnect: (job: ImportJob) => void;
}) {
  const source = () => SOURCES[props.job.source];
  const label = () => phaseLabel(props.job.source, props.job.phase);
  const percent = () => {
    const fraction = phaseFraction(props.job.phase);
    return fraction === null ? undefined : Math.round(fraction * 100);
  };

  return (
    <Item size="sm" role="listitem" aria-label={source().name}>
      <Item.Icon aria-hidden="true">
        <Dynamic component={source().icon} />
      </Item.Icon>
      <Item.Content>
        <Item.Title>{source().name}</Item.Title>
        <Item.Description>{label()}</Item.Description>
      </Item.Content>
      <Item.Actions>
        <Show when={!props.job.dismissable}>
          <span
            role="progressbar"
            aria-label={label()}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percent()}
            class="flex items-center gap-1.5 text-xs tabular-nums text-ink-muted"
          >
            <ProgressRing fraction={phaseFraction(props.job.phase)} />
            <Show when={percent() !== undefined}>{percent()}%</Show>
          </span>
        </Show>
        <Show when={failedAction(props.job) === 'reconnect'}>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => props.onReconnect(props.job)}
          >
            {t('importJobs.reconnect', { source: source().name })}
          </Button>
        </Show>
        <Show when={failedAction(props.job) === 'details'}>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => props.onOpen(props.job)}
          >
            {t('importJobs.viewDetails')}
          </Button>
        </Show>
        <Show when={props.job.sessionId && props.job.phase.kind !== 'failed'}>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t('importJobs.openImport', {
              source: source().name,
            })}
            tooltip={t('importJobs.openImport', { source: source().name })}
            onClick={() => props.onOpen(props.job)}
          >
            <ArrowSquareOut class="size-4 shrink-0" />
          </Button>
        </Show>
        <Show when={props.job.dismissable}>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t('importJobs.dismissImport', {
              source: source().name,
            })}
            tooltip={t('importJobs.dismissImport', { source: source().name })}
            onClick={() => props.onDismiss(props.job)}
            onMouseDown={keepKeyboard}
          >
            <X class="size-4 shrink-0" />
          </Button>
        </Show>
      </Item.Actions>
    </Item>
  );
}

/**
 * Background imports as a pill in the corner that opens into one row per
 * job. Moving jobs show their progress; settled ones can be dismissed.
 */
export function ImportJobsTray(props: {
  jobs: readonly ImportJob[];
  expanded: boolean;
  onExpandedChange: (expanded: boolean) => void;
  onOpen: (job: ImportJob) => void;
  onDismiss: (job: ImportJob) => void;
  onReconnect: (job: ImportJob) => void;
}) {
  return (
    <Show when={props.jobs.length > 0}>
      <section
        aria-label={t('importJobs.trayLabel')}
        class="pointer-events-auto flex flex-col items-end gap-2"
      >
        <Show when={props.expanded}>
          <Surface
            hideBorder
            role="list"
            class="flex w-full flex-col rounded-2xl glass bg-toast p-1"
          >
            <Index each={props.jobs}>
              {(job) => (
                <ImportJobRow
                  job={job()}
                  onOpen={props.onOpen}
                  onDismiss={props.onDismiss}
                  onReconnect={props.onReconnect}
                />
              )}
            </Index>
          </Surface>
        </Show>
        <Surface
          hideBorder
          class="flex size-auto items-center rounded-full glass bg-toast p-0.5"
        >
          <Button
            variant="ghost"
            size="sm"
            aria-expanded={props.expanded}
            aria-label={
              props.expanded
                ? t('importJobs.hideImports')
                : t('importJobs.showImports')
            }
            onClick={() => props.onExpandedChange(!props.expanded)}
          >
            <Show when={props.jobs.some((job) => !job.dismissable)}>
              <ProgressRing fraction={overallFraction(props.jobs)} />
            </Show>
            <span>{t('importJobs.summary', { count: props.jobs.length })}</span>
            <CaretUp
              class={cn(
                'size-4 shrink-0 motion-safe:transition-transform',
                props.expanded && 'rotate-180'
              )}
            />
          </Button>
        </Surface>
      </section>
    </Show>
  );
}
