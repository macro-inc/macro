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

  return {
    isOpen(comment: PrPageComment): boolean {
      // Add the backend's resolved flag to this default-collapsed condition when available.
      return choices[key(comment)] ?? !prCommentIsOutdated(comment);
    },
    setOpen(comment: PrPageComment, open: boolean) {
      setChoices(key(comment), open);
    },
  };
}
