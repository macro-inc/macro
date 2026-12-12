import { fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { RoutineDescribe } from './routine-describe';

describe('describe a routine', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('drafts on Enter, but not on Enter that confirms an input method', () => {
    const onDescribe = vi.fn(async () => undefined);
    render(() => <RoutineDescribe onDescribe={onDescribe} />);
    const box = screen.getByRole('textbox', { name: 'Describe your routine' });
    fireEvent.input(box, { target: { value: '毎朝メールを整理' } });
    fireEvent.keyDown(box, { key: 'Enter', isComposing: true });
    // WebKit commits a candidate with isComposing false but keyCode 229.
    fireEvent.keyDown(box, { key: 'Enter', keyCode: 229 });
    expect(onDescribe).not.toHaveBeenCalled();
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onDescribe).toHaveBeenCalledWith('毎朝メールを整理');
  });

  it('keeps Shift+Enter as a new line in the overview box, and drafts on Enter', () => {
    // The overview box pauses its rotating examples for reduced motion.
    vi.stubGlobal('matchMedia', () => ({
      matches: true,
      addEventListener() {},
      removeEventListener() {},
    }));
    const onDescribe = vi.fn(async () => undefined);
    render(() => <RoutineDescribe inline onDescribe={onDescribe} />);
    const box = screen.getByRole('textbox', { name: 'Describe your routine' });
    expect(box.tagName).toBe('TEXTAREA');
    fireEvent.input(box, { target: { value: 'Every morning\nsort my email' } });
    const newline = fireEvent.keyDown(box, { key: 'Enter', shiftKey: true });
    // Not cancelled, so the browser inserts the line break.
    expect(newline).toBe(true);
    expect(onDescribe).not.toHaveBeenCalled();
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onDescribe).toHaveBeenCalledWith('Every morning\nsort my email');
  });
});
