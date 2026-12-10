import { formatCompactRelativeTimestamp } from '@entity/utils/timestamp';
import CheckCircle from '@icon/system/regular/check-circle.svg';
import ClipboardText from '@icon/system/regular/clipboard-text.svg';
import DownloadSimple from '@icon/system/regular/download-simple.svg';
import Info from '@icon/system/regular/info.svg';
import Plug from '@icon/system/regular/plug.svg';
import type {
  ImportPlan,
  ImportSettlement,
  ImportWorkspace,
  ReviewOutcome,
  SessionNotification,
} from '@service-agent-fold/generated/types';
import { Button } from '@ui/components/Button';
import { Tooltip } from '@ui/components/Tooltip';
import { Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';

function reviewSummary(
  payload: ReviewOutcome,
  settled: boolean,
  viewerId?: string
) {
  const total = payload.items.length;
  const failed = payload.items.filter((item) => !!item.error).length;
  const uncertain = payload.items.filter(
    (item) => item.status === 'unknown' && !item.error
  ).length;
  const completed = payload.items.filter(
    (item) => item.status === 'completed'
  ).length;
  const approved = payload.items.filter(
    (item) => item.status === 'completed' || item.status === 'submitting'
  ).length;
  const actor = payload.by === viewerId ? 'You' : 'Owner';
  const count = `${total} ${total === 1 ? 'item' : 'items'}`;
  let summary: string;
  if (payload.outcome === 'dismissed') {
    summary = `${actor} dismissed ${count}`;
  } else if (payload.outcome === 'refused') {
    // Nothing started; the review is open again, unchanged.
    return { summary: 'Not started · review still open', failed: true };
  } else if (settled) {
    summary = `Review finished · ${completed} of ${count} completed`;
  } else if (payload.outcome === 'approved') {
    summary = `${actor} approved ${count}`;
  } else {
    summary = `${actor} approved ${approved} of ${count}`;
  }
  if (failed) summary += ` · ${failed} failed`;
  if (uncertain) summary += ` · ${uncertain} unconfirmed`;
  return { summary, failed: failed > 0 || uncertain > 0 };
}

function countLabel(count: number, one: string, many: string) {
  return `${count} ${count === 1 ? one : many}`;
}

/** Events stored before Linear and Jira imports carry no source: Notion's. */
function importLabel(source: ImportWorkspace = 'notion') {
  return match(source)
    .with('notion', () => 'Import')
    .with('linear', () => 'Linear import')
    .with('jira', () => 'Jira import')
    .with('asana', () => 'Asana import')
    .with('hubspot', () => 'HubSpot import')
    .with('attio', () => 'Attio import')
    .with('clickup', () => 'ClickUp import')
    .with('google_drive', () => 'Google Drive import')
    .exhaustive();
}

function importPlanSummary(plan: ImportPlan) {
  // Tracker plans copy projects and turn issues into tasks.
  const counts = match(plan.source ?? 'notion')
    .with('notion', () => {
      let notion = `${plan.copy} to copy`;
      if (plan.taskLists)
        notion += ` · ${countLabel(plan.taskLists, 'task list', 'task lists')}`;
      return notion;
    })
    .with('linear', 'jira', 'asana', 'clickup', () =>
      [
        countLabel(plan.taskLists, 'task', 'tasks'),
        ...(plan.copy ? [countLabel(plan.copy, 'project', 'projects')] : []),
      ].join(' · ')
    )
    .with('hubspot', 'attio', () => countLabel(plan.copy, 'record', 'records'))
    .with('google_drive', () => countLabel(plan.copy, 'item', 'items'))
    .exhaustive();
  let summary = `${importLabel(plan.source)} plan ready · ${counts}`;
  if (plan.byHand)
    summary += ` · ${plan.byHand} ${plan.byHand === 1 ? 'needs' : 'need'} you`;
  return { summary, failed: false };
}

/** Counts only: an import report's error text can quote source content. */
function importSettlementSummary(report: ImportSettlement) {
  const ending = match(report.outcome)
    .with('completed', () => 'finished')
    .with('failed', () => 'failed')
    .with('cancelled', () => 'cancelled')
    .exhaustive();
  const heading = `${importLabel(report.source)} ${ending}`;
  let summary = `${heading} · ${report.imported} of ${report.planned} imported`;
  const failures = report.failureCount ?? report.failures.length;
  if (failures) summary += ` · ${failures} failed`;
  if (report.partialDatabaseRows) {
    const rows = report.partialDatabaseRows;
    summary += ` · ${rows} ${rows === 1 ? 'row' : 'rows'} from unfinished databases`;
  }
  const handCount = report.handItems.length;
  if (handCount)
    summary += ` · ${handCount} ${handCount === 1 ? 'needs' : 'need'} you`;
  return {
    summary,
    failed: report.outcome === 'failed' || failures > 0,
  };
}

/** System facts stay on one line on desktop and mobile, outside messages. */
export function SessionEventRow(props: {
  event: SessionNotification;
  viewerId?: string;
  /** The host supplies navigation only when the subject can be opened. */
  onOpenReview?: (subjectId: string) => void;
}) {
  const display = () =>
    match(props.event)
      .with({ kind: 'app.connected' }, (event) => ({
        icon: Plug,
        summary: `${event.payload.app} connected`,
        failed: false,
        review: false,
      }))
      .with({ kind: 'review.decided' }, (event) => ({
        icon: ClipboardText,
        ...reviewSummary(event.payload, false, props.viewerId),
        review: true,
      }))
      .with({ kind: 'review.settled' }, (event) => ({
        icon: CheckCircle,
        ...('import' in event.payload
          ? importSettlementSummary(event.payload.import)
          : reviewSummary(event.payload, true, props.viewerId)),
        review: true,
      }))
      .with({ kind: 'import.planned' }, (event) => ({
        icon: DownloadSimple,
        ...importPlanSummary(event.payload),
        review: true,
      }))
      .with({ kind: 'subagent.finished' }, (event) => ({
        icon: CheckCircle,
        summary: `${event.payload.title} · ${event.payload.status}`,
        failed: event.payload.status === 'failed',
        review: false,
      }))
      .exhaustive((_unknown) => ({
        icon: Info,
        summary: 'System event',
        failed: false,
        review: false,
      }));
  const exactTime = () => {
    const date = new Date(props.event.createdAt);
    return Number.isNaN(date.getTime())
      ? props.event.createdAt
      : date.toLocaleString(undefined, {
          dateStyle: 'full',
          timeStyle: 'long',
        });
  };
  return (
    <div
      role="status"
      class="flex min-w-0 items-center gap-2 py-1 text-xs"
      classList={{
        'text-failure': display().failed,
        'text-ink-muted': !display().failed,
      }}
    >
      <span aria-hidden="true" class="size-4 shrink-0 [&>svg]:size-4">
        <Dynamic component={display().icon} />
      </span>
      <span class="min-w-0 flex-1 truncate">
        <Tooltip label={display().summary} as="span" class="block truncate">
          <span>{display().summary}</span>
        </Tooltip>
      </span>
      <time
        class="shrink-0 text-ink-extra-muted"
        dateTime={props.event.createdAt}
        title={exactTime()}
      >
        {formatCompactRelativeTimestamp(props.event.createdAt)}
      </time>
      <Show when={display().review && props.onOpenReview}>
        {(open) => (
          <Button
            variant="ghost"
            size="xs"
            class="shrink-0"
            onClick={() => open()(props.event.subjectId)}
          >
            View review
          </Button>
        )}
      </Show>
    </div>
  );
}
