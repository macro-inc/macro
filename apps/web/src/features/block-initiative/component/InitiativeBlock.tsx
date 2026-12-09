import { ViewBreadcrumbs } from '@app/components/view-shell';
import { ProjectDetail } from '@app/features/projects/project-detail';
import { SidePanel } from '@components/app/side-panel';
import { useBlockId } from '@core/block';
import { ListEntityMetadataQueryProvider } from '@entity';

/** The block adapter: the only place that reads the block id. */
export default function InitiativeBlock() {
  const id = useBlockId();
  return <InitiativeProject id={id} />;
}

/**
 * The same project view the Tasks route renders, behind the Projects flag,
 * with the tag sets and breadcrumb root the Tasks view supplies there.
 */
export function InitiativeProject(props: { id: string }) {
  const value = () => `initiative:${props.id}`;
  return (
    <ListEntityMetadataQueryProvider>
      <ViewBreadcrumbs.Root value={value()} onChange={() => {}}>
        <SidePanel.Root floating defaultOpen={false}>
          <div class="flex size-full min-h-0 min-w-0 flex-col overflow-hidden">
            <ProjectDetail
              route={{ id: props.id, section: 'overview' }}
              breadcrumb={{
                entry: {
                  value: value(),
                  data: { type: 'initiative', id: props.id },
                },
                order: 0,
              }}
            />
          </div>
        </SidePanel.Root>
      </ViewBreadcrumbs.Root>
    </ListEntityMetadataQueryProvider>
  );
}
