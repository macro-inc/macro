import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import { AiUsageLimitDialogView } from './ai-usage-limit-dialog';

afterEach(cleanup);

it('tells an agent account it has no Macro AI and offers nothing to buy', () => {
  const onClose = vi.fn();
  const onOpenSettings = vi.fn();
  render(() => (
    <AiUsageLimitDialogView
      open
      code="ai_agent_account_not_included"
      // Even with a plan to upgrade and credits on offer, none is shown.
      freePlan
      resetsAt="2027-01-01T00:00:00Z"
      offer={{
        mode: 'credits',
        packsCents: [1_000, 2_500],
        packCents: 1_000,
        teamCard: true,
        creditsDeclined: false,
        autoReload: {
          minimumBalanceCents: 500,
          targetBalanceCents: 2_500,
          monthlyLimit: '',
          paymentFailed: false,
        },
        pending: false,
      }}
      onClose={onClose}
      onOpenSettings={onOpenSettings}
    />
  ));

  expect(screen.getByRole('dialog')).toBeTruthy();
  // No credit amounts, reload mode or limit field: only a way to close it.
  expect(screen.queryAllByRole('radio')).toHaveLength(0);
  expect(screen.queryAllByRole('textbox')).toHaveLength(0);
  expect(screen.getAllByRole('button')).toHaveLength(1);

  fireEvent.click(screen.getByRole('button'));
  expect(onClose).toHaveBeenCalledOnce();
  expect(onOpenSettings).not.toHaveBeenCalled();
});

it('still offers a paid user credits for an exhausted allowance', () => {
  render(() => (
    <AiUsageLimitDialogView
      open
      code="ai_allowance_exhausted"
      freePlan={false}
      offer={{
        mode: 'credits',
        packsCents: [1_000],
        packCents: 1_000,
        teamCard: false,
        creditsDeclined: false,
        pending: false,
      }}
      onClose={() => {}}
      onOpenSettings={() => {}}
    />
  ));

  expect(screen.getAllByRole('radio').length).toBeGreaterThan(0);
  expect(screen.getAllByRole('button').length).toBeGreaterThan(1);
});
