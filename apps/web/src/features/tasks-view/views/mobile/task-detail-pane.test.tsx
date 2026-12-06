import { Property } from '@property';
import { usePeopleAndAgentsEditor } from '@property/agent-field/people-and-agents-editor';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { MobileTaskEditors } from './task-detail-pane';

afterEach(cleanup);

describe('MobileTaskEditors', () => {
  it("opens a task's Agent and Assignees in the touch sheet", () => {
    let chosen: ReturnType<typeof usePeopleAndAgentsEditor> | undefined;
    function Probe() {
      chosen = usePeopleAndAgentsEditor();
      return null;
    }
    render(() => (
      <MobileTaskEditors>
        <Probe />
      </MobileTaskEditors>
    ));

    expect(chosen?.(SYSTEM_PROPERTY_IDS.AGENT)).toBe(Property.SheetEditor);
    expect(chosen?.(SYSTEM_PROPERTY_IDS.ASSIGNEES)).toBe(Property.SheetEditor);
    expect(chosen?.(SYSTEM_PROPERTY_IDS.STATUS)).toBeUndefined();
  });
});
