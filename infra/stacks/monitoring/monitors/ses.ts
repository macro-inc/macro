// SES sending reputation.
//
// Adopted from monitors created by hand in the Datadog UI. Do not edit a
// monitor here and in the UI at the same time — this file wins on deploy.
import { adopted } from '../adopted';
import { notify } from '../notify';

// https://us5.datadoghq.com/monitors/1333601
// Recovery thresholds below the triggers: on 2026-12-03 the rate dipped just
// under 5% and back several times while reputation stayed poor, so the page
// opened and closed around one sustained problem.
adopted('ses-bounce-rate', {
  name: '[SES] Bounce Rate Increasing',
  type: 'query alert',
  query:
    'avg(last_1h):avg:aws.ses.reputation_bounce_rate{aws_account:569036502058} > 0.05',
  message: `SES Bounce Rate Increasing.

${notify({ pages: true })}`,
  monitorThresholds: {
    critical: '0.05',
    criticalRecovery: '0.045',
    warning: '0.03',
    warningRecovery: '0.025',
  },
  onMissingData: 'default',
  notifyAudit: false,
  includeTags: false,
  newHostDelay: 300,
  evaluationDelay: 900,
});

// https://us5.datadoghq.com/monitors/4178105
// No warning: SES has reported a flat 0.47% complaint rate since at least
// 2026-10-15 while recording no complaints, so a 0.1% warning never cleared.
adopted('ses-complaint-rate', {
  name: '[SES] Complaint Rate Increasing',
  type: 'query alert',
  query:
    'avg(last_1h):avg:aws.ses.reputation_complaint_rate{aws_account:569036502058} > 0.005',
  message: `SES complaint rate is {{value}}. SES may pause sending at 0.5%.

${notify({ pages: true })}`,
  monitorThresholds: {
    critical: '0.005',
  },
  onMissingData: 'default',
  notifyAudit: false,
  includeTags: false,
  newHostDelay: 300,
  evaluationDelay: 900,
});

// https://us5.datadoghq.com/monitors/4757927
// Notify only, no warning band: an hour over 250 sends is a volume signal,
// not proof of abuse. On 2026-11-20 and 12-03 accepted mail made the same
// spike (the 12-03 page was a four-minute crossing at 253), and the bounce
// rate monitor stays the page for reputation.
adopted('ses-high-email-sends', {
  name: '[SES] HIGH EMAIL SENDS',
  type: 'query alert',
  query: 'sum(last_1h):avg:aws.ses.send.sum{*} by {aws_account} > 250',
  message: `SES accepted {{value}} sends in the last hour (normal peak about 200). Check which sender is sending before blocking anyone: a burst of real notification or invite mail looks the same.

${notify({ pages: false })}`,
  monitorThresholds: {
    critical: '250',
  },
  onMissingData: 'default',
  notifyAudit: false,
  includeTags: true,
  newGroupDelay: 60,
  evaluationDelay: 900,
});
