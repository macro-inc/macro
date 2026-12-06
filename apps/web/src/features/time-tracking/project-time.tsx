import type { EntityDetailNavigationOptions } from '@app/components/entity-detail/entity-detail-target';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { enableTimeTracking } from '@core/constant/featureFlags';
import { Skeleton } from '@ui/components/Skeleton';
import { type JSX, Show, Suspense } from 'solid-js';
import {
  REPORT_TASK_PARTS,
  ReportPerson,
  saveCsv,
  useReportClock,
} from './report-host';
import { TimeTrackingProvider } from './time-tracking-provider';
import { MobileProjectTime } from './views/mobile/project-time';
import { ProjectTimeDesktop } from './views/project-time';

type ProjectTimeProps = {
  project: { id: string; name: string };
  /** Opens a task from a report row; returns whether it opened. */
  onOpenTask(
    task: { id: string },
    options?: EntityDetailNavigationOptions
  ): boolean;
};

function reportProps(props: ProjectTimeProps) {
  return {
    get project() {
      return props.project;
    },
    clock: useReportClock(),
    person: (userId: string) => <ReportPerson userId={userId} />,
    task: REPORT_TASK_PARTS,
    onOpenTask: (taskId: string, options?: EntityDetailNavigationOptions) => {
      props.onOpenTask({ id: taskId }, options);
    },
  };
}

/** A project's Time tab on desktop and tablets, with the CSV export. */
export function ProjectTimeTab(props: ProjectTimeProps): JSX.Element {
  const view = reportProps(props);
  return (
    <Suspense
      fallback={<Skeleton.List label={t('common.loading')} variant="entity" />}
    >
      <TimeTrackingProvider>
        <ProjectTimeDesktop {...view} save={saveCsv} />
      </TimeTrackingProvider>
    </Suspense>
  );
}

/** A project's time on a phone's one-page project, behind `enable-time-tracking`. */
export function ProjectTimeEntry(props: ProjectTimeProps): JSX.Element {
  const flag = useFeatureFlag(enableTimeTracking);
  const view = reportProps(props);
  return (
    <Show when={flag().enabled}>
      <Suspense
        fallback={
          <Skeleton.List label={t('common.loading')} variant="entity" />
        }
      >
        <TimeTrackingProvider>
          <MobileProjectTime {...view} />
        </TimeTrackingProvider>
      </Suspense>
    </Show>
  );
}
