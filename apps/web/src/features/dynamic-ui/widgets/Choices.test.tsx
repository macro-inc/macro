import { cleanup, fireEvent, render, waitFor } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  type ViewReplyHost,
  ViewReplyProvider,
} from '../context/generative-ui';
import type { ChoiceOption } from '../view';
import { Choices, joinedReply, pickedBy } from './Choices';

afterEach(cleanup);

const OPTIONS: ChoiceOption[] = [
  { label: 'January 12', reply: 'Plan for January 12.' },
  {
    label: 'January 21',
    description: 'With the webinar',
    reply: 'Plan for January 21.',
  },
  { label: 'February 2', reply: 'Plan for February 2.' },
];

function host(answer?: string) {
  const [sent, setSent] = createSignal(answer);
  const send = vi.fn(async (text: string) => {
    setSent(text);
    return true;
  });
  const value: ViewReplyHost = { send, answer: sent, canReply: () => true };
  return { value, send };
}

describe('Choices', () => {
  it('sends the picked option as the next message, once', async () => {
    const { value, send } = host();
    const view = render(() => (
      <ViewReplyProvider host={value}>
        <Choices prompt="Which date?" options={OPTIONS} />
      </ViewReplyProvider>
    ));
    const option = view.getByRole('button', { name: /January 21/ });
    fireEvent.click(option);
    await waitFor(() =>
      expect(send).toHaveBeenCalledWith('Plan for January 21.')
    );
    await waitFor(() =>
      expect(option.getAttribute('aria-pressed')).toBe('true')
    );
    fireEvent.click(view.getByRole('button', { name: /February 2/ }));
    expect(send).toHaveBeenCalledTimes(1);
    expect(
      (view.getByRole('button', { name: /February 2/ }) as HTMLButtonElement)
        .disabled
    ).toBe(true);
  });

  it('shows what a later message picked and takes no more input', () => {
    const { value, send } = host('Plan for February 2.');
    const view = render(() => (
      <ViewReplyProvider host={value}>
        <Choices prompt="Which date?" options={OPTIONS} allowOther />
      </ViewReplyProvider>
    ));
    expect(
      view
        .getByRole('button', { name: /February 2/ })
        .getAttribute('aria-pressed')
    ).toBe('true');
    expect(view.queryByRole('textbox')).toBeNull();
    fireEvent.click(view.getByRole('button', { name: /January 12/ }));
    expect(send).not.toHaveBeenCalled();
  });

  it('sends several picks together, in the options’ order', async () => {
    const { value, send } = host();
    const view = render(() => (
      <ViewReplyProvider host={value}>
        <Choices prompt="Which dates?" options={OPTIONS} multiple />
      </ViewReplyProvider>
    ));
    fireEvent.click(view.getByRole('checkbox', { name: /February 2/ }));
    fireEvent.click(view.getByRole('checkbox', { name: /January 12/ }));
    fireEvent.click(view.getByRole('button', { name: 'Send' }));
    await waitFor(() =>
      expect(send).toHaveBeenCalledWith(
        'Plan for January 12.\nPlan for February 2.'
      )
    );
  });

  it('sends an answer of the person’s own', async () => {
    const { value, send } = host();
    const view = render(() => (
      <ViewReplyProvider host={value}>
        <Choices prompt="Which date?" options={OPTIONS} allowOther />
      </ViewReplyProvider>
    ));
    fireEvent.input(view.getByRole('textbox'), {
      target: { value: 'Mid March' },
    });
    fireEvent.submit(
      view.getByRole('textbox').closest('form') as HTMLFormElement
    );
    await waitFor(() => expect(send).toHaveBeenCalledWith('Mid March'));
    await waitFor(() => expect(view.getByText('Mid March')).toBeTruthy());
  });

  it('is read-only where nothing can answer', () => {
    const view = render(() => (
      <Choices prompt="Which date?" options={OPTIONS} />
    ));
    expect(
      (view.getByRole('button', { name: /January 12/ }) as HTMLButtonElement)
        .disabled
    ).toBe(true);
  });
});

describe('replies', () => {
  it('joins picks one to a line and reads them back', () => {
    const reply = joinedReply(OPTIONS, [2, 0]);
    expect(reply).toBe('Plan for January 12.\nPlan for February 2.');
    expect(pickedBy(OPTIONS, reply, true)).toEqual([0, 2]);
    expect(pickedBy(OPTIONS, ' Plan for January 21. ', false)).toEqual([1]);
    expect(pickedBy(OPTIONS, 'Something else', false)).toEqual([]);
  });
});
