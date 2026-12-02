import { routineContent } from '@app/features/routines/routine-navigation';
import { globalSplitManager } from '@app/signal/splitLayout';
import { ArtifactAccessSections } from '../components/access-sections';

const OPEN_BESIDE = {
  preferNewSplit: true,
  activate: true,
  referredFrom: null,
} as const;

function openDatabase(databaseId: string) {
  globalSplitManager()?.openWithSplit(
    { type: 'database', id: databaseId },
    OPEN_BESIDE
  );
}

function openRoutine(routineId: string) {
  globalSplitManager()?.openWithSplit(routineContent(routineId), OPEN_BESIDE);
}

/**
 * The artifact's sections in its Details side panel, on desktop and in the
 * touch details sheet, opening its database and routines beside it.
 */
export function ArtifactAccessPanel(props: { documentId: string }) {
  return (
    <ArtifactAccessSections
      documentId={props.documentId}
      onOpenDatabase={openDatabase}
      onOpenRoutine={openRoutine}
    />
  );
}
