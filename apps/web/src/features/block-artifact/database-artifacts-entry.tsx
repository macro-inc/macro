/**
 * App adapter for a database's share dialog: the artifacts that share reads
 * of it with everyone who can open them, whether or not those people can
 * open the database. Each one's owner withdraws a read in its Access tab.
 */
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { For } from 'solid-js';
import { useArtifactsExposingDatabase } from './queries/shared-reads';

/** The artifacts sharing reads of `databaseId`, each opening its page. */
export function DatabaseArtifactsSharing(props: { databaseId: string }) {
  const artifacts = useArtifactsExposingDatabase(() => props.databaseId);
  const listed = () => (artifacts.isSuccess ? artifacts.data : []);
  const open = (documentId: string) =>
    globalSplitManager()?.openWithSplit(
      { type: 'artifact', id: documentId },
      { preferNewSplit: true, activate: true, referredFrom: null }
    );
  return (
    <ul class="flex flex-col gap-1.5 p-4 text-sm text-ink">
      <For each={listed()}>
        {(artifact) => (
          <li>
            <button
              type="button"
              class="text-left hover:underline"
              onClick={() => open(artifact.documentId)}
            >
              {t('artifactAccess.exposingRow', {
                name: artifact.name,
                reads: artifact.reads.join(', '),
              })}
            </button>
          </li>
        )}
      </For>
    </ul>
  );
}
