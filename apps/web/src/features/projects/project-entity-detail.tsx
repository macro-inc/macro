import { SidePanel } from '@components/app/side-panel';
import type { ProjectSection } from './core/project';
import { ProjectDetail } from './project-detail';

/** What a host keeps for a project it shows: its section, and where it goes. */
export type ProjectEntityDetailOptions = {
  section: ProjectSection;
  /** The discussion message a notification names. */
  discussionId?: string;
  /** The project's place in the host's breadcrumbs. */
  breadcrumbOrder: number;
  onSectionChange?(section: ProjectSection): void;
  onDelete?(): void;
};

/** A task project's detail in an entity detail host, with its side panel. */
export function ProjectEntityDetail(
  props: ProjectEntityDetailOptions & {
    projectId: string;
    navigationRequest?: number | string;
  }
) {
  return (
    <SidePanel.Root>
      <div class="flex h-full min-h-0 flex-col">
        <ProjectDetail
          navigationRequest={props.navigationRequest}
          route={{
            id: props.projectId,
            section: props.section,
            discussionId: props.discussionId,
          }}
          breadcrumb={{
            entry: {
              value: `initiative:${props.projectId}`,
              data: { type: 'initiative', id: props.projectId },
            },
            order: props.breadcrumbOrder,
          }}
          onSectionChange={props.onSectionChange}
          onDelete={props.onDelete}
        />
      </div>
    </SidePanel.Root>
  );
}
