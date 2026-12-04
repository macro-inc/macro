/**
 * The harness's issue report route (`POST /brain/teammate/issue-reports`,
 * `teammates/issue_reports.rs` in `services/agent_harness_service`), reached
 * through the agent's relay, and what the runtime does around it: mask the
 * report, send it in the wake's trace, and tell the owner once it is posted.
 */
import { z } from 'zod';
import {
  askHarness,
  failure,
  type HarnessPorts,
  type Unanswered,
} from '../../context/harness.ts';
import type { Log } from '../../context/log.ts';
import { maskSecrets } from '../../redaction/index.ts';

/** The relay's path to the route. */
export const issueReportRoute = 'brain/teammate/issue-reports';

/** The log stream a report that didn't get through is recorded in. */
export const issuesStream = 'issues';

/**
 * What went wrong (`IssueCategory` in `crates/teammate_issue_reports`):
 * a Macro service answered with an error; Macro answered with empty or
 * garbled data; Macro gives you no way to do something your work needs;
 * Macro refused you something your work needs; a site outside Macro
 * blocked you (a CAPTCHA you couldn't pass, a ban), which isn't Macro's
 * fault and goes to engineers at a lower priority.
 */
export const IssueCategory = z.enum([
  'macroServiceError',
  'emptyOrGarbledData',
  'missingCapability',
  'permissionDenied',
  'externalSiteBlocked',
]);
export type IssueCategory = z.infer<typeof IssueCategory>;

/** A report, as the teammate or its code writes it. */
export type Issue = {
  /** One line on what is broken. */
  readonly summary: string;
  readonly category: IssueCategory;
  /** What you were doing when it broke. */
  readonly whatIWasDoing: string;
  /** What you tried before giving up. */
  readonly whatITried: string;
  /** The capability or function that failed (`mailbox.readMyEmail`). */
  readonly capability?: string;
  /** The trace that shows it; the current wake's when left out. */
  readonly traceId?: string;
};

/** Who filed it: the teammate, or the runtime's code on its own. */
export type IssueSource = 'agent' | 'mailbox' | 'blocker';

/** The route's answer (`ReportOutcome` in the crate). */
export const ReportAnswer = z.discriminatedUnion('outcome', [
  z.object({ outcome: z.literal('posted') }),
  z.object({ outcome: z.literal('repeated'), reports: z.number().int() }),
  z.object({ outcome: z.literal('recorded') }),
  z.object({ outcome: z.literal('rateLimited') }),
]);
export type ReportAnswer = z.infer<typeof ReportAnswer>;

/** What filing a report came to. */
export type Filed = ReportAnswer | Unanswered;

/** How a line to the owner went. */
export type Told = 'sent' | 'failed' | 'timed_out';

/** What filing needs: the relay, spans, a log, and the facts only the process knows. */
export type IssuePorts = HarnessPorts & {
  readonly log: Pick<Log, 'event'>;
  /** The wake a script's process runs in; none outside one. */
  readonly wakeId: () => string | undefined;
  /** A new report id (UUIDv7). */
  readonly id: () => string;
  /** The runtime this teammate runs, as a short name. */
  readonly runtimeVersion: () => string;
  /** Say a line in the owner's DM, waiting a bounded time; never throws. */
  readonly tellOwner: (text: string) => Promise<Told>;
};

/** What the owner hears once a report reaches Macro's engineers. */
export const toldOwnerLine = (summary: string): string =>
  `I reported a problem with Macro to Macro's engineers: ${summary}`;

/** The trace id in a W3C `traceparent` (`00-<trace>-<span>-<flags>`). */
const traceOf = (traceparent: string | undefined): string | undefined =>
  traceparent?.split('-')[1];

/**
 * File `issue` with Macro's engineers, in the trace of the span it runs in,
 * and tell the owner in one line when it was posted as news (a repeat of a
 * problem already reported, or one recorded where no channel is set, is not
 * news). Masks the report first. Never throws: a report that didn't get
 * through is logged (`issues` stream) and answered as a value.
 */
export const fileIssue = (
  ports: IssuePorts,
  issue: Issue,
  source: IssueSource
): Promise<Filed> =>
  ports.trace('teammate.report_issue', async (span) => {
    span.set('report.category', issue.category);
    span.set('report.source', source);
    const masked = (text: string) => maskSecrets(text.trim()).value;
    const id = ports.id();
    span.set('report.id', id);
    // The harness's span joins this one's trace, which is the wake's.
    const traceparent = span.traceparent();
    const traceId = issue.traceId ?? traceOf(traceparent);
    const answer = await askHarness(ports, issueReportRoute, ReportAnswer, {
      body: {
        id,
        category: issue.category,
        summary: masked(issue.summary),
        whatIWasDoing: masked(issue.whatIWasDoing),
        whatITried: masked(issue.whatITried),
        ...(issue.capability === undefined
          ? {}
          : { capability: issue.capability }),
        ...(traceId === undefined ? {} : { traceId }),
        runtimeVersion: ports.runtimeVersion(),
      },
      wakeId: ports.wakeId(),
      traceparent,
    });
    if (answer.outcome !== 'answered') {
      const failed = failure(answer);
      for (const [key, value] of Object.entries(failed))
        span.set(`report.${key}`, value);
      await ports.log.event(issuesStream, {
        report_issue: source,
        id,
        category: issue.category,
        ...failed,
      });
      return answer;
    }
    const filed = answer.value;
    span.set('report.outcome', filed.outcome);
    if (filed.outcome === 'posted') {
      const told = await ports.tellOwner(toldOwnerLine(masked(issue.summary)));
      span.set('report.owner_told', told);
      if (told !== 'sent')
        await ports.log.event(issuesStream, { owner_told: told, id });
    }
    return filed;
  });
