import { t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import type { ProjectListGroupBy } from './project';

/** The heading of the group of projects without a value for `groupBy`. */
export function noGroupValueLabel(groupBy: ProjectListGroupBy): string {
  return match(groupBy)
    .with('assignee', () => t('viewMenus.unassigned'))
    .with('status', () => t('tasksView.noStatus'))
    .with('priority', () => t('tasksView.noPriority'))
    .with('none', () => '')
    .exhaustive();
}
