import { t } from '@app/lib/i18n';
import { usePdfThreadCommentsContext } from '@block-pdf/store/comments/threadContext';
import type { PdfRootLayout } from '@block-pdf/type/comments';
import {
  MobileDrawer,
  scrollToFocusedInput,
} from '@components/app/mobile/MobileDrawer';
import { useSplitBackInterceptor } from '@components/app/split-layout/back-interceptor';
import { isRoot } from '@core/comments/commentType';
import { CommentsContext, ThreadBody } from '@core/comments/Thread';
import { createTheme } from '@core/component/LexicalMarkdown/theme';
import { Key } from '@solid-primitives/keyed';
import { createEffect, createMemo } from 'solid-js';
import { usePdfComments } from '../context/pdf-comments-context';

/** Half the screen for a saved thread, as the Markdown comment drawer opens. */
const THREAD_DRAWER_HEIGHT = 50;

const drawerCommentTheme = createTheme({ root: 'text-base' });

function getCommentComposerInput(): HTMLElement | null {
  return document.querySelector<HTMLElement>(
    '[data-pdf-comment-drawer] [contenteditable="true"]'
  );
}

/**
 * The active PDF thread, or the composer of a new comment, in a bottom sheet
 * on touch, where the right-margin cards would sit off screen. Dismissing it
 * deactivates the thread, which also discards an unsent draft.
 */
export function CommentThreadDrawer() {
  const comments = usePdfComments();
  const commentsContext = usePdfThreadCommentsContext(() => {});

  const activeRoot = createMemo<PdfRootLayout | undefined>(() => {
    const activeThreadId = comments.activeThreadId();
    if (activeThreadId == null) return undefined;
    return comments
      .all()
      .find(
        (comment): comment is PdfRootLayout =>
          isRoot(comment) && comment.threadId === activeThreadId
      );
  });

  // The comment layout rebuilds every root when any comment changes; keying
  // by thread keeps a reply being typed from remounting with it.
  const activeRoots = createMemo(() => {
    const root = activeRoot();
    return root ? [root] : [];
  });
  const isOpen = createMemo(() => activeRoot() != null);

  const handleOpenChange = (open: boolean) => {
    if (!open) comments.clearActiveThread();
  };

  createEffect(() => {
    if (!isOpen()) return;
    useSplitBackInterceptor(() => {
      handleOpenChange(false);
      return true;
    });
  });

  return (
    <MobileDrawer
      side="bottom"
      open={isOpen()}
      onOpenChange={handleOpenChange}
      closeOnOutsidePointerStrategy="pointerdown"
      preventScroll={false}
      preventScrollbarShift={false}
      initialFocusEl={getCommentComposerInput() ?? undefined}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          aria-label={t('mobile.comments')}
          targetHeight={activeRoot()?.isNew ? undefined : THREAD_DRAWER_HEIGHT}
          class="select-none [&_[contenteditable=true]]:select-text"
          data-pdf-comment-drawer
        >
          <MobileDrawer.Handle class="pb-1" />
          <MobileDrawer.ScrollBody
            class="px-3"
            onFocusIn={(e: FocusEvent) => scrollToFocusedInput(e)}
          >
            <CommentsContext.Provider value={commentsContext}>
              <Key each={activeRoots()} by="threadId">
                {(root) => (
                  <div class="shrink-0">
                    <ThreadBody
                      comment={root()}
                      isActive
                      theme={drawerCommentTheme}
                      actionsDropdown
                    />
                  </div>
                )}
              </Key>
            </CommentsContext.Provider>
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
