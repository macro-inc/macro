import type { ThreadId } from '@core/comments/commentType';
import type { CommentsContextType } from '@core/comments/Thread';
import { usePdfComments } from '../../context/pdf-comments-context';
import { usePdfDocument } from '../../context/pdf-document-context';
import { useCreateMessageComment } from './commentOperations';

export function usePdfThreadCommentsContext(
  setThreadHeight: CommentsContextType['setThreadHeight']
): CommentsContextType {
  const pdf = usePdfDocument();
  const comments = usePdfComments();
  const setActiveThread = (threadId: ThreadId | null) => {
    if (threadId == null) {
      comments.clearActiveThread();
    } else {
      comments.activateThread(threadId);
    }
  };

  const createComment = useCreateMessageComment();

  return {
    setActiveThread,
    setThreadHeight,
    canComment: () => !pdf.isNested() && pdf.permissions.canComment(),
    isDocumentOwner: pdf.permissions.isOwner,
    documentId: pdf.documentId(),
    documentType: 'pdf',
    messageOperations: { createComment },
    highlightedCommentId: () => null,
  };
}
