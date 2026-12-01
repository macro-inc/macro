/**
 * The video review as the app mounts it, in the video block and in Drive's
 * detail pane: Macro comments on the document, and a Comments toggle in the
 * header after Download.
 */

import { t } from '@app/lib/i18n';
import { SidePanel } from '@components/app/side-panel';
import { getDisplayName, tryMacroId } from '@core/user';
import { VideoReview } from './video-review';
import { useMacroComments } from './views/macro-comments';

const displayName = (userId: string) =>
  getDisplayName(tryMacroId(userId), { emailFallback: 'local-part' }) ||
  t('video.someone');

export function MacroVideoReview(props: {
  documentId: string;
  videoUrl: string | undefined;
  fileType: string | null | undefined;
  canComment: boolean;
  /** Delete other people's comments (the document's owner). */
  canModerate: boolean;
}) {
  const comments = useMacroComments({
    documentId: () => props.documentId,
    canComment: () => props.canComment,
    canModerate: () => props.canModerate,
    displayName,
  });

  return (
    <VideoReview
      videoUrl={props.videoUrl}
      fileType={props.fileType}
      comments={comments}
      headerActions={SidePanel.HeaderActions}
    />
  );
}
