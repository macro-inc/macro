/** @vitest-environment jsdom */
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CallRecordingSharingMenu } from '../CallControls/CallSharingMenu';

afterEach(cleanup);

function setup(stopped = false) {
  const onStopRecording = vi.fn();
  render(() => (
    <CallRecordingSharingMenu
      sharedWithTeam={false}
      disabled={false}
      onToggle={vi.fn()}
      onOpenChange={vi.fn()}
      channelName="Engineers"
      recordingStopped={stopped}
      onStopRecording={onStopRecording}
    />
  ));
  return { onStopRecording };
}

async function openMenu(name: string) {
  const trigger = screen.getByRole('button', { name });
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'ArrowDown' });
  await screen.findByRole('menu');
}

describe('call recording menu', () => {
  it('stops the recording for everyone', async () => {
    const { onStopRecording } = setup();
    await openMenu('Recording: Share with channel');

    const stop = screen.getByRole('menuitem', { name: 'Stop recording' });
    stop.focus();
    fireEvent.keyDown(stop, { key: 'Enter' });

    expect(onStopRecording).toHaveBeenCalledOnce();
  });

  it('shows a stopped recording, which cannot be stopped again', async () => {
    const { onStopRecording } = setup(true);
    await openMenu('Recording stopped: Share with channel');

    const row = screen.getByRole('menuitem', { name: 'Recording stopped' });
    expect(row.getAttribute('aria-disabled')).toBe('true');

    fireEvent.keyDown(row, { key: 'Enter' });
    fireEvent.click(row);
    expect(onStopRecording).not.toHaveBeenCalled();
  });
});
