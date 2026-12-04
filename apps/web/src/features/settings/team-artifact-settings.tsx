/**
 * Team › General's artifact rows, for team admins and owners with artifacts
 * on: the switch that allows public artifact links, and the queue of public
 * pages visitors reported.
 */
import {
  useArtifactReports,
  useArtifactTeamSettings,
  useReviewArtifactReports,
  useUpdateArtifactTeamSettings,
} from '@app/features/block-artifact/queries/public';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import type { ArtifactReportDecision } from '@service-storage/generated/schemas/artifactReportDecision';
import type { ArtifactReportResponse } from '@service-storage/generated/schemas/artifactReportResponse';
import { Button, ToggleSwitch } from '@ui';
import { createMemo, For, Show } from 'solid-js';
import { SettingsCard, SettingsRow, SettingsSection } from './primitives';

/** "Allow public artifact links": off by default. */
export function PublicArtifactLinksRow() {
  const settings = useArtifactTeamSettings(() => true);
  const update = useUpdateArtifactTeamSettings();
  return (
    <SettingsRow
      label="Allow public artifact links"
      description="Off by default. Lets members share artifacts with anyone who has the link. Turning it off stops every public artifact page the team’s members own."
      hideDescriptionOnMobile
    >
      <ToggleSwitch
        size="md"
        label="Allow public artifact links"
        labelClass="sr-only"
        checked={settings.data?.publicLinksEnabled ?? false}
        disabled={!settings.isSuccess || update.isPending}
        onChange={(checked) =>
          update.mutate(checked, {
            onError: () =>
              toast.failure('Failed to change public artifact links.'),
          })
        }
      />
    </SettingsRow>
  );
}

/** One reported page and every open report of it. */
type ReportedPage = {
  documentId: string;
  name: string;
  reports: ArtifactReportResponse[];
};

/** Reports arrive newest first; a page keeps its newest report's place. */
function groupByPage(reports: ArtifactReportResponse[]): ReportedPage[] {
  const pages = new Map<string, ReportedPage>();
  for (const report of reports) {
    const page = pages.get(report.documentId);
    if (page) {
      page.reports.push(report);
    } else {
      pages.set(report.documentId, {
        documentId: report.documentId,
        name: report.name,
        reports: [report],
      });
    }
  }
  return [...pages.values()];
}

function reportDate(createdAt: string): string {
  return new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' }).format(
    new Date(createdAt)
  );
}

/**
 * "Reported artifact pages", shown only while visitors' reports are open.
 * Take down turns the page's link off; either choice closes its reports.
 */
export function ReportedArtifactPages() {
  const reports = useArtifactReports(() => true);
  const review = useReviewArtifactReports();
  const pages = createMemo(() =>
    reports.isSuccess ? groupByPage(reports.data) : []
  );

  const decide = async (
    page: ReportedPage,
    decision: ArtifactReportDecision
  ) => {
    try {
      await review.mutateAsync({ documentId: page.documentId, decision });
      toast.success(
        decision === 'take_down'
          ? `Took down “${page.name}”`
          : `Kept “${page.name}”`
      );
    } catch {
      toast.failure('Failed to review the reports.');
    }
  };

  return (
    <Show when={pages().length > 0}>
      <SettingsSection
        title="Reported artifact pages"
        description="Public pages visitors reported. Take down turns the page’s link off; Dismiss keeps it."
      >
        <SettingsCard>
          <For each={pages()}>
            {(page) => (
              <SettingsRow
                label={page.name}
                align="start"
                stackOnNarrow
                description={
                  <ul class="flex flex-col gap-1">
                    <For each={page.reports}>
                      {(report) => (
                        <li>
                          <span class="text-ink-extra-muted">
                            {reportDate(report.createdAt)} ·{' '}
                          </span>
                          {report.reason}
                        </li>
                      )}
                    </For>
                  </ul>
                }
              >
                <div class="flex shrink-0 items-center gap-1">
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={review.isPending}
                    onClick={() =>
                      fireAndForget(decide(page, 'dismiss'), 'artifact-reports')
                    }
                  >
                    Dismiss
                  </Button>
                  <Button
                    variant="danger"
                    size="sm"
                    disabled={review.isPending}
                    onClick={() =>
                      fireAndForget(
                        decide(page, 'take_down'),
                        'artifact-reports'
                      )
                    }
                  >
                    Take down
                  </Button>
                </div>
              </SettingsRow>
            )}
          </For>
        </SettingsCard>
      </SettingsSection>
    </Show>
  );
}
