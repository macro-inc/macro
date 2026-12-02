/** A round's summary.md and views.json, from its run records. */
import type { RunRecord } from './run';

const pct = (part: number, whole: number) => (whole ? `${Math.round((part / whole) * 100)}%` : '-');
const mean = (values: number[]) => (values.length ? values.reduce((a, b) => a + b, 0) / values.length : Number.NaN);
const fixed = (value: number) => (Number.isNaN(value) ? '-' : value.toFixed(1));
const median = (values: number[]) => {
  if (!values.length) return Number.NaN;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
};
const cell = (text: string) => text.replace(/\|/g, '\\|').replace(/\n+/g, ' ');

function finalView(record: RunRecord) {
  return [...record.views].reverse().find((attempt) => attempt.decoded)?.decoded ?? null;
}

export function summary(round: string, meta: Record<string, unknown>, records: RunRecord[]): string {
  const lines: string[] = [`# Generative UI eval, round ${round}`, ''];
  for (const [key, value] of Object.entries(meta)) lines.push(`- ${key}: ${value}`);
  lines.push('');

  const groups = new Map<string, RunRecord[]>();
  for (const record of records) {
    const key = `${record.model}|${record.surface}`;
    groups.set(key, [...(groups.get(key) ?? []), record]);
  }

  lines.push('## Per model', '');
  lines.push(
    '| model | surface | runs | presented a view | valid first try | valid after retries | expected widget | session view read its data in the program | judge component / faithful / clarity | median prose words after view | median latency s | input tok (cached) / output tok |',
    '|---|---|---|---|---|---|---|---|---|---|---|---|',
  );
  for (const [key, group] of [...groups].sort()) {
    const [model, surface] = key.split('|');
    const presented = group.filter((record) => record.metrics.presented);
    const judged = group.filter((record) => record.judge);
    lines.push(
      `| ${model} | ${surface} | ${group.length} | ${presented.length} | ${presented.filter((r) => r.metrics.validFirstTry).length}/${presented.length} | ${presented.filter((r) => r.metrics.validAfterRetries).length}/${presented.length} | ${pct(group.filter((r) => r.metrics.expectedHit).length, group.length)} | ${surface === 'session' ? `${group.filter((r) => r.metrics.readInProgram).length}/${group.filter((r) => r.metrics.readInProgram !== null).length}` : '-'} | ${fixed(mean(judged.map((r) => r.judge?.component ?? 0)))} / ${fixed(mean(judged.map((r) => r.judge?.faithfulness ?? 0)))} / ${fixed(mean(judged.map((r) => r.judge?.clarity ?? 0)))} | ${median(presented.map((r) => r.metrics.proseWords)) || 0} | ${fixed(median(group.map((r) => r.metrics.latencyMs / 1000)))} | ${Math.round(mean(group.map((r) => r.metrics.inputTokens)))} (${Math.round(mean(group.map((r) => r.metrics.cachedInputTokens)))}) / ${Math.round(mean(group.map((r) => r.metrics.outputTokens)))} |`,
    );
  }
  lines.push('');

  lines.push('## Widget types used (final views)', '');
  for (const [key, group] of [...groups].sort()) {
    const counts = new Map<string, number>();
    for (const record of group) for (const type of record.metrics.widgetTypes) counts.set(type, (counts.get(type) ?? 0) + 1);
    const listed = [...counts].sort((a, b) => b[1] - a[1]).map(([type, count]) => `${type} ${count}`);
    lines.push(`- ${key.replace('|', ' / ')}: ${listed.join(', ') || 'none'}`);
  }
  lines.push('');

  const cases = [...new Set(records.map((record) => record.caseId))];
  for (const surface of ['session', 'chat'] as const) {
    const models = [...new Set(records.filter((r) => r.surface === surface).map((record) => record.model))].sort();
    if (!models.length) continue;
    lines.push(`## Per case (${surface}): widgets, judge c/f/cl`, '');
    lines.push(`| case | ${models.join(' | ')} |`, `|---|${models.map(() => '---').join('|')}|`);
    for (const caseId of cases) {
      const row = models.map((model) => {
        const record = records.find((r) => r.caseId === caseId && r.model === model && r.surface === surface);
        if (!record) return '';
        const widgets = record.metrics.widgetTypes.join('+') || (record.metrics.presented ? 'invalid' : 'no view');
        const score = record.judge ? ` ${record.judge.component}/${record.judge.faithfulness}/${record.judge.clarity}` : '';
        const retry = record.metrics.validAfterRetries && !record.metrics.validFirstTry ? ' (retried)' : '';
        return `${record.metrics.expectedHit ? '' : '✗ '}${widgets}${retry}${score}`;
      });
      lines.push(`| ${caseId} | ${row.join(' | ')} |`);
    }
    lines.push('', '✗ = no expected widget type in the final view.', '');
  }

  lines.push('## Failures and low scores', '');
  for (const record of records) {
    const problems: string[] = [];
    if (record.error) problems.push(`run error: ${record.error.slice(0, 300)}`);
    for (const attempt of record.views.filter((view) => view.error)) problems.push(`decode: ${attempt.error}`);
    for (const program of record.programs.filter((p) => p.outcome.status === 'failed' && !p.outcome.presented.some((v) => v.error))) {
      problems.push(`program failed: ${(program.outcome.error ?? '').slice(0, 200)}`);
    }
    if (!record.metrics.expectedHit) {
      problems.push(`expected widget missed: used ${record.metrics.widgetTypes.join(', ') || 'no view'}`);
    }
    if (record.judge) {
      for (const [dimension, reason] of [
        ['component', record.judge.componentReason],
        ['faithfulness', record.judge.faithfulnessReason],
        ['clarity', record.judge.clarityReason],
      ] as const) {
        if (record.judge[dimension] <= 3) problems.push(`${dimension} ${record.judge[dimension]}: ${reason}`);
      }
    }
    if (problems.length) {
      lines.push(`- **${record.model} / ${record.surface} / ${record.caseId}**`);
      for (const problem of problems) lines.push(`  - ${cell(problem)}`);
    }
  }
  lines.push('');
  return lines.join('\n');
}

/** Every decoded final view, for the web's screenshot fixture. */
export function viewsFixture(records: RunRecord[]) {
  return records
    .map((record) => ({
      id: `${record.caseId}--${record.model}--${record.surface}`,
      caseId: record.caseId,
      prompt: record.ask,
      model: record.model,
      surface: record.surface,
      view: finalView(record),
    }))
    .filter((entry) => entry.view !== null);
}
