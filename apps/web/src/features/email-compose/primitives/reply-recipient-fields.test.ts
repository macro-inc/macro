import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  EmailFormRecipients,
  EmailRecipient,
} from '../core/email-recipient';
import { convertContactInfoToEmailRecipient } from '../core/recipient-conversion';
import { addUserMentionToCc } from './mention-to-cc';
import { createReplyRecipientFields } from './reply-recipient-fields';

const alice: EmailRecipient = {
  kind: 'custom',
  id: 'alice',
  data: { id: 'alice', email: 'alice@example.com', invalid: false },
};
const disposers: (() => void)[] = [];
afterEach(() => {
  disposers.splice(0).forEach((dispose) => dispose());
  document.body.replaceChildren();
});

function setup(initial: EmailFormRecipients, disabled = false) {
  const container = document.createElement('div');
  document.body.append(container);
  return createRoot((dispose) => {
    disposers.push(dispose);
    const [values, setValues] = createSignal(initial);
    const onChange = vi.fn();
    const fields = createReplyRecipientFields({
      values,
      container: () => container,
      disabled: () => disabled,
      onChange,
      setValues: (field, recipients) =>
        setValues((prev) => ({ ...prev, [field]: recipients })),
    });
    return { dispose, fields, values, onChange, container };
  });
}

describe('reply recipient fields', () => {
  it('moves recipients without duplicating the destination and schedules the change', () => {
    const state = setup({ to: [alice], cc: [alice], bcc: [] });
    state.fields.handleRecipientDrop('cc', alice, 'to');
    expect(state.values()).toEqual({ to: [], cc: [alice], bcc: [] });
    expect(state.fields.showCc()).toBe(true);
    expect(state.onChange).toHaveBeenCalledOnce();
    state.fields.setRecipients('bcc', [alice]);
    expect(state.values().bcc).toEqual([alice]);
    expect(state.onChange).toHaveBeenCalledTimes(2);
  });

  it('keeps the panel open for recipient popovers and releases its outside listener', () => {
    const state = setup({ to: [alice], cc: [alice], bcc: [] });
    const otherPopover = document.createElement('div');
    otherPopover.dataset.popperPositioner = '';
    document.body.append(otherPopover);
    const popover = document.createElement('div');
    popover.dataset.popperPositioner = '';
    document.body.append(popover);
    state.fields.setShowExpandedRecipients(true);
    state.container.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    popover.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    expect(state.fields.showExpandedRecipients()).toBe(true);
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    expect(state.fields.showExpandedRecipients()).toBe(false);
    expect(state.fields.showCc()).toBe(true);
    expect(state.fields.showBcc()).toBe(false);
    state.dispose();
    state.fields.setShowExpandedRecipients(true);
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    expect(state.fields.showExpandedRecipients()).toBe(true);
  });

  it('reports Cc and Bcc as visible whenever those rows already hold recipients', () => {
    const replyAll = setup({ to: [alice], cc: [alice], bcc: [] });
    expect(replyAll.fields.showCc()).toBeUndefined();
    expect(replyAll.fields.isCcVisible()).toBe(true);
    expect(replyAll.fields.isBccVisible()).toBe(false);

    replyAll.fields.setRecipients('bcc', [alice]);
    expect(replyAll.fields.isBccVisible()).toBe(true);

    replyAll.fields.setRecipients('cc', []);
    expect(replyAll.fields.isCcVisible()).toBe(false);
  });

  it("puts the cursor in Cc when the phone's arrow opens Cc and Bcc", async () => {
    const state = setup({ to: [alice], cc: [], bcc: [] });
    // jsdom lays nothing out.
    const field = () => {
      const input = document.createElement('input');
      input.getBoundingClientRect = () => new DOMRect(0, 0, 200, 24);
      return input;
    };
    // The Cc row an earlier tap closed left its field behind.
    state.fields.setCcRef(field());
    const arrow = document.createElement('button');
    state.container.append(arrow);
    arrow.focus();
    state.fields.toggleMobileDrawerCcBcc();
    expect(state.fields.isCcVisible()).toBe(true);
    expect(state.fields.isBccVisible()).toBe(true);
    // The view mounts the rows it shows.
    const cc = field();
    state.fields.setCcRef(cc);
    state.container.append(cc);
    await vi.waitFor(() => expect(document.activeElement).toBe(cc));

    state.fields.toggleMobileDrawerCcBcc();
    expect(state.fields.isCcVisible()).toBe(false);
    expect(document.activeElement).toBe(cc);
  });

  it("shows a reply-all's hidden Bcc from the phone's arrow, with the cursor in it", async () => {
    const state = setup({ to: [alice], cc: [alice], bcc: [] });
    expect(state.fields.mobileDrawerCcBccOpen()).toBe(false);
    state.fields.toggleMobileDrawerCcBcc();
    expect(state.fields.isBccVisible()).toBe(true);
    expect(state.fields.mobileDrawerCcBccOpen()).toBe(true);
    const bcc = document.createElement('input');
    bcc.getBoundingClientRect = () => new DOMRect(0, 0, 200, 24);
    state.fields.setBccRef(bcc);
    state.container.append(bcc);
    await vi.waitFor(() => expect(document.activeElement).toBe(bcc));

    // Closing hides only the empty row; the next tap shows it again.
    state.fields.toggleMobileDrawerCcBcc();
    expect(state.fields.isCcVisible()).toBe(true);
    expect(state.fields.isBccVisible()).toBe(false);
    state.fields.toggleMobileDrawerCcBcc();
    expect(state.fields.isBccVisible()).toBe(true);
  });

  it("shows Cc from the phone's arrow when only Bcc holds people", () => {
    const state = setup({ to: [alice], cc: [], bcc: [alice] });
    state.fields.toggleMobileDrawerCcBcc();
    expect(state.fields.isCcVisible()).toBe(true);
  });

  it("leaves the rows alone while the composer can't be edited", () => {
    const state = setup({ to: [alice], cc: [], bcc: [] }, true);
    state.fields.toggleMobileDrawerCcBcc();
    expect(state.fields.isCcVisible()).toBe(false);
    expect(state.fields.isBccVisible()).toBe(false);
  });
});

describe('mention recipients', () => {
  it('adds a known contact once and leaves recipients in To or Bcc untouched', () => {
    const contact = convertContactInfoToEmailRecipient({
      email: 'person@example.com',
      name: 'Person',
    });
    const setCc = vi.fn();
    const onRecipientAdded = vi.fn();
    const params = {
      mention: { email: contact.data.email },
      recipientOptions: [contact],
      toRecipients: [],
      ccRecipients: [],
      bccRecipients: [],
      setCc,
      onRecipientAdded,
    };
    addUserMentionToCc(params);
    expect(setCc).toHaveBeenCalledWith([contact]);
    expect(onRecipientAdded).toHaveBeenCalledWith(contact.data.email);
    setCc.mockClear();
    onRecipientAdded.mockClear();
    for (const field of ['toRecipients', 'ccRecipients', 'bccRecipients'])
      addUserMentionToCc({ ...params, [field]: [contact] });
    expect(setCc).not.toHaveBeenCalled();
    expect(onRecipientAdded).not.toHaveBeenCalled();
  });
});
