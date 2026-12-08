/**
 * An approval request as the agent's routes give it (`agent_approvals` in
 * document storage), parsed at the boundary.
 */
import { z } from 'zod';
import { dangers } from '../browser/danger.ts';

export const ApprovalStatusSchema = z.enum([
  'open',
  'approved',
  'declined',
  'expired',
]);
export type ApprovalStatus = z.infer<typeof ApprovalStatusSchema>;

export const ApprovalViewSchema = z.object({
  requestId: z.string(),
  status: ApprovalStatusSchema,
  danger: z.enum(dangers),
  expiresAt: z.string(),
  answeredAt: z.string().nullable(),
});
export type ApprovalView = z.infer<typeof ApprovalViewSchema>;
