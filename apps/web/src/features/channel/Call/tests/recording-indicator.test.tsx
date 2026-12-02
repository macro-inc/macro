import { render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  RECORDING_STOPPED_NOTICE_MS,
  RecordingIndicator,
} from '../components/RecordingIndicator';
import type { CallRecordingStatus } from '../primitives/create-call-recording';

afterEach(() => vi.useRealTimers());

describe('RecordingIndicator', () => {
  it('says the call is recorded, then briefly that it stopped', async () => {
    vi.useFakeTimers();
    const [status, setStatus] = createSignal<CallRecordingStatus>('recording');
    render(() => <RecordingIndicator status={status()} />);
    expect(screen.getByRole('status').textContent).toBe('Recording');

    setStatus('stopped');
    expect(screen.getByRole('status').textContent).toBe('Recording stopped');

    vi.advanceTimersByTime(RECORDING_STOPPED_NOTICE_MS);
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('shows nothing for a call that is not recorded', () => {
    render(() => <RecordingIndicator status="off" />);
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('shows nothing for a call joined after its recording stopped', () => {
    render(() => <RecordingIndicator status="stopped" />);
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('offers the owner Stop recording beside the pill', async () => {
    const onStop = vi.fn();
    render(() => <RecordingIndicator status="recording" onStop={onStop} />);
    await userEvent.click(
      screen.getByRole('button', { name: 'Stop recording' })
    );
    expect(onStop).toHaveBeenCalledOnce();
  });

  it('offers no stop to anyone else', () => {
    render(() => <RecordingIndicator status="recording" />);
    expect(screen.queryByRole('button', { name: 'Stop recording' })).toBeNull();
  });
});
