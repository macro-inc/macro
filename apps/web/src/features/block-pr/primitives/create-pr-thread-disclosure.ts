import type { Accessor } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { PrPageComment } from '../context/pr-page-read-model';

export function prCommentIsOutdated(comment: PrPageComment): boolean {
  return (
    comment.source === 'review_comment' &&
    comment.line == null &&
    comment.originalLine != null
  );
}

/** The page owns choices across filtered rows and Overview/Changes remounts. */
export function createPrThreadDisclosure(scope: Accessor<string>) {
  const [choices, setChoices] = createStore<Record<string, boolean>>({});
  const key = (comment: PrPageComment) =>
    JSON.stringify([scope(), comment.source, comment.id]);
  // Add a real resolved flag here when available; labels keep their own outdated test.
  const isCollapsible = (comment: PrPageComment) =>
    prCommentIsOutdated(comment);

  return {
    isCollapsible,
    isOpen(comment: PrPageComment): boolean {
      if (!isCollapsible(comment)) return true;
      return choices[key(comment)] ?? false;
    },
    setOpen(comment: PrPageComment, open: boolean) {
      if (!isCollapsible(comment)) return;
      setChoices(key(comment), open);
    },
  };
}
