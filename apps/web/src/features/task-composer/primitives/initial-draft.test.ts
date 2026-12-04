import { saveTaskComposerDraft } from '@block-md/util/taskComposerStorage';
import { afterEach, expect, it } from 'vitest';
import { initialTaskDraft, titleTakesFocus } from './initial-draft';

const storage = { storageKey: 'initial-draft-test', expiryMs: null };
const viewer = () => 'macro|viewer@example.com';

afterEach(() => localStorage.clear());

function saveDraft(title: string) {
  saveTaskComposerDraft({ title, content: '', propertyValues: {} }, storage);
}

it('gives the caret to a restored draft whose title has text', () => {
  saveDraft('Follow up on the invoice');
  const { initialState } = initialTaskDraft({}, viewer, storage);

  expect(initialState.title).toBe('Follow up on the invoice');
  expect(titleTakesFocus(initialState, false)).toBe(true);
});

it('gives the caret to an empty title', () => {
  const { initialState } = initialTaskDraft({}, viewer, storage);

  expect(titleTakesFocus(initialState, false)).toBe(true);
});

it('leaves a title the opener filled in waiting for the user', () => {
  saveDraft('An older draft');
  const { initialState } = initialTaskDraft(
    { initialTitle: 'Ship the launch checklist' },
    viewer,
    storage
  );

  expect(initialState.title).toBe('Ship the launch checklist');
  expect(titleTakesFocus(initialState, false)).toBe(false);
  expect(titleTakesFocus(initialState, true)).toBe(true);
});
