import { t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import type { SessionCodeDetails } from '../../core/session-code-details';

type PullRequestStatus = NonNullable<
  SessionCodeDetails['pullRequest']
>['status'];

/** A PR's status in words, for anyone who can't tell it by the glyph's color. */
export function pullRequestStatusLabel(status: PullRequestStatus) {
  if (!status) return undefined;
  return match(status)
    .with('open', () => t('agentWork.open'))
    .with('draft', () => t('agentWork.draft'))
    .with('merged', () => t('agentWork.merged'))
    .with('closed', () => t('agentWork.closed'))
    .exhaustive();
}
