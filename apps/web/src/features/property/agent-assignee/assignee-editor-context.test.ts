import { createComponent, createRoot, type JSX } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  type AssigneeEditorComponent,
  AssigneeEditorProvider,
  useAssigneeEditor,
} from './assignee-editor-context';

const SHEET: AssigneeEditorComponent = () => null;

/** The editor a pill under these providers (outermost first) opens. */
function chosenUnder(
  editors: readonly (AssigneeEditorComponent | undefined)[]
): AssigneeEditorComponent | undefined {
  return createRoot((dispose) => {
    let chosen: () => AssigneeEditorComponent | undefined = () => undefined;
    const Probe = () => {
      chosen = useAssigneeEditor();
      return null;
    };
    const tree = editors.reduceRight<() => JSX.Element>(
      (children, editor) => () =>
        createComponent(AssigneeEditorProvider, {
          editor,
          get children() {
            return children();
          },
        }),
      () => createComponent(Probe, {})
    );
    tree();
    const editor = chosen();
    dispose();
    return editor;
  });
}

describe("a view's choice of Assignees editor", () => {
  it('reaches the pills inside a phone view', () => {
    expect(chosenUnder([SHEET])).toBe(SHEET);
  });

  it('leaves pills outside any choice on their own editor', () => {
    expect(chosenUnder([])).toBeUndefined();
    expect(chosenUnder([undefined])).toBeUndefined();
  });

  it("keeps an outer view's choice where an inner one chooses none", () => {
    expect(chosenUnder([SHEET, undefined])).toBe(SHEET);
  });
});
