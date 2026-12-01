import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { ArtifactSurface } from '../../components/artifact-surface';
import type { ArtifactEmbedProps } from '../shared/artifact-embed-parts';

/**
 * The page embedded in a document on touch: live, but it takes no input
 * there. Tapping it opens the artifact full screen, where it is used.
 */
export function MobileArtifactEmbed(props: ArtifactEmbedProps) {
  const { openWithSplit } = useSplitLayout();
  const open = () =>
    openWithSplit(
      { type: 'artifact', id: props.documentId },
      { activate: true }
    );
  return (
    // A frame is interactive content, which a <button> may not hold.
    <div
      role="button"
      tabIndex={0}
      aria-label={t('artifacts.embedOpen', { name: props.name })}
      class="relative size-full cursor-pointer"
      onClick={open}
      onKeyDown={(event) => {
        if (event.key !== 'Enter' && event.key !== ' ') return;
        event.preventDefault();
        open();
      }}
    >
      <ArtifactSurface
        documentId={props.documentId}
        scene={props.scene}
        props={props.props}
        host="embed"
        interactive={false}
        onContentHeight={props.onContentHeight}
      />
    </div>
  );
}
