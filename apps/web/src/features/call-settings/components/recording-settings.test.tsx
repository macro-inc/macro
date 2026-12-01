import type { CallRecordingSettings } from '@service-call/client';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { RecordingSettings } from './recording-settings';

afterEach(cleanup);

function renderWith(initial: CallRecordingSettings) {
  const [settings, setSettings] = createSignal(initial);
  const saved: CallRecordingSettings[] = [];
  render(() => (
    <RecordingSettings
      settings={settings()}
      pending={false}
      error={false}
      onRetry={() => {}}
      onChange={(next) => {
        saved.push(next);
        setSettings(next);
      }}
    />
  ));
  const toggle = (name: string) =>
    screen.getByRole('switch', { name }) as HTMLInputElement;
  return {
    saved,
    record: () => toggle('Record calls'),
    notice: () => toggle('Tell people they’re being recorded'),
  };
}

describe('Settings › Calls › Recording', () => {
  it('turns recording off and keeps the notice choice for when it is back on', () => {
    const view = renderWith({
      recordingEnabled: true,
      participantNotice: true,
    });
    expect(view.record().checked).toBe(true);
    expect(view.notice().checked).toBe(true);

    fireEvent.click(view.record());

    expect(view.saved).toEqual([
      { recordingEnabled: false, participantNotice: true },
    ]);
    // Nobody is told about a recording that does not happen.
    expect(view.notice().checked).toBe(false);
    expect(view.notice().disabled).toBe(true);

    fireEvent.click(view.record());
    expect(view.notice().checked).toBe(true);
    expect(view.notice().disabled).toBe(false);
  });

  it('turns the notice on while recording', () => {
    const view = renderWith({
      recordingEnabled: true,
      participantNotice: false,
    });

    fireEvent.click(view.notice());

    expect(view.saved).toEqual([
      { recordingEnabled: true, participantNotice: true },
    ]);
  });
});
