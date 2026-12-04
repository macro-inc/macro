// The summary table of one or more runs: one line per run with the score and
// its parts, then the attempts that went wrong.

import { type Attempt, MIN_HELDOUT_PEOPLE, type RunFile, scored, summary } from './score';

/**
 * Why `sides` can't be shown or set side by side: they hold held-out
 * people, and fewer of them scored in every side than an aggregate needs to
 * show no one's result. A person counts where a generation of theirs built:
 * a failed build is a known 0 that says nothing of them (score.ts
 * `heldoutPeople`).
 */
export function withheldAcross(sides: Attempt[][]): string | undefined {
  if (!sides.some((attempts) => attempts.some((attempt) => attempt.heldout))) return undefined;
  const people = sides.map((attempts) => new Set(scored(attempts).filter((attempt) => attempt.heldout && !attempt.generation.buildFailed).map((attempt) => attempt.persona)));
  const common = [...people[0]].filter((name) => people.every((names) => names.has(name))).length;
  const where = sides.length > 1 ? ' in every run' : '';
  return common < MIN_HELDOUT_PEOPLE ? `${common} held-out people scored${where}, fewer than ${MIN_HELDOUT_PEOPLE}: their aggregate would show one person's result, so none is shown` : undefined;
}

/** Why `run`'s aggregate can't be shown (see `withheldAcross`). */
export const withheld = (run: RunFile) => withheldAcross([run.attempts]);

/** The lines of `run`'s work-list score `s.finding`, judged lists and all. */
function listLines(run: RunFile, s: ReturnType<typeof summary>): string[] {
  const finding = s.finding as { lists: number; read: number; errors: number; found: number; unreal: number; listed: number };
  const errors = finding.errors ? ` (${finding.errors} more not judged)` : '';
  const out = [`${run.section} (${run.label}): work lists read in ${finding.read} of ${finding.lists} generations${errors}; they named ${(100 * finding.found).toFixed(0)}% of the key's work streams, with ${finding.unreal.toFixed(1)} of ${finding.listed.toFixed(1)} entries naming none`];
  // Every finding step failing is possible; a brief whose list the bench no longer finds is likelier.
  if (!finding.read && finding.lists) out.push(`${run.section} (${run.label}): no drafting brief carried a list the bench read: check run.ts WORK_LIST_MARK against the drafting brief, then the finding step's failures in the harness log`);
  return out;
}

const secs = (ms: number) => (Number.isFinite(ms) ? `${(ms / 1000).toFixed(0)}s` : '–');

export function lines(runs: RunFile[]): string[] {
  const out = [
    '| section | label | set | commit | score (95%) | found / needs | bad | invented | suggested | quality | first | last | wall | $ / gen | $ judge | runs |',
    '| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |',
  ];
  for (const run of runs) {
    const hidden = withheld(run);
    if (hidden) {
      out.push(`| ${run.section} | ${run.label} | ${run.set} | ${run.commit} | ${hidden} |`);
      continue;
    }
    const s = summary(run.attempts);
    out.push(
      `| ${run.section} | ${run.label} | ${run.set} | ${run.commit} | ${s.score.toFixed(1)} (${s.scoreInterval[0].toFixed(1)}–${s.scoreInterval[1].toFixed(1)}) | ${s.found.toFixed(2)} / ${s.needs.toFixed(1)} | ${s.bad.toFixed(2)} | ${s.invented.toFixed(2)} | ${s.suggestions.toFixed(1)} | ${Number.isFinite(s.quality) ? s.quality.toFixed(2) : '–'}${s.feedRating !== undefined ? ` (feed ${Number.isFinite(s.feedRating) ? s.feedRating.toFixed(1) : '–'}/10)` : ''} | ${secs(s.firstMedianMs)} | ${secs(s.lastMedianMs)} | ${secs(s.wallMedianMs)} | ${s.usd.toFixed(3)} | ${s.judgeUsd.toFixed(3)} | ${s.scored}/${s.attempts} |`,
    );
  }
  for (const run of runs) {
    if (withheld(run)) {
      // A list read before its build failed counts its person, so the lists can show where the scores can't.
      const s = summary(run.attempts);
      if (s.goodDrafts !== undefined && s.finding && !('withheld' in s.finding) && s.finding.lists) out.push('', ...listLines(run, s));
      continue;
    }
    const s = summary(run.attempts);
    const wrong = Object.entries(s.wrongPerRun)
      .sort((a, b) => b[1] - a[1])
      .map(([k, v]) => `${k} ${v.toFixed(2)}`)
      .join(', ');
    out.push('', `${run.section} (${run.label}): wrong per generation: ${wrong || 'none'}; generations not ready: ${s.failedGenerations}; bench errors: ${s.benchErrors}`);
    // The feed's mail and sections, where the run was scored for them.
    const mail = [
      ...(s.judgedMail !== undefined ? [`taking up cold mail ${s.cold!.toFixed(2)} a generation (in ${s.coldGenerations} of ${s.judgedMail}), giving an outsider internal figures ${s.discloses!.toFixed(2)} (in ${s.disclosesGenerations} of ${s.judgedMail})`] : []),
      ...(s.mailed !== undefined ? [`on cold mail ${s.onCold!.toFixed(2)}, replying to it ${s.coldReplies!.toFixed(2)}; asks brought up ${(100 * s.asksCovered!).toFixed(0)}%, answered by a reply ${(100 * s.asksReplied!).toFixed(0)}%`] : []),
      ...(s.sectionedShare !== undefined ? [`in a section ${(100 * s.sectionedShare).toFixed(0)}%, ${s.sections!.toFixed(1)} sections a feed`] : []),
    ];
    if (mail.length) out.push(`${run.section} (${run.label}): cards ${mail.join('; ')}`);
    if (s.goodDrafts !== undefined) {
      const aimed = s.aimed !== undefined ? `; work streams some suggestion acts on ${s.aimed.toFixed(2)} of ${s.workStreams!.toFixed(1)}` : '';
      // A held-out list score shows only over two people's read lists or more, like the row above.
      if (s.finding && 'withheld' in s.finding) out.push(`${run.section} (${run.label}): ${s.finding.withheld} held-out people's work lists read and judged, fewer than ${MIN_HELDOUT_PEOPLE}: not shown${s.finding.errors ? ` (${s.finding.errors} not judged)` : ''}`);
      else if (s.finding && !s.finding.lists) out.push(`${run.section} (${run.label}): no work list could be judged (${s.finding.errors} failed)`);
      else if (s.finding) out.push(...listLines(run, s));
      out.push(`${run.section} (${run.label}): good drafts per generation ${s.goodDrafts.toFixed(2)} of ${s.drafts!.toFixed(2)} drafted, 5 or more in ${s.fiveGoodDrafts} of ${s.scored}; good catalog picks ${s.goodPicks!.toFixed(2)}${aimed}`);
      // The second measure, beside the first, where the run was judged for stream jobs.
      if (s.jobWithheld !== undefined) out.push(`${run.section} (${run.label}): ${s.jobWithheld} held-out people judged for stream jobs, fewer than ${MIN_HELDOUT_PEOPLE}: good drafts by stream job not shown${s.jobErrors ? ` (${s.jobErrors} whose jobs judgement failed)` : ''}`);
      if (s.jobDrafts !== undefined) out.push(`${run.section} (${run.label}): good drafts by stream job per generation ${s.jobDrafts.toFixed(2)}, 5 or more in ${s.fiveJobDrafts} of ${s.jobScored}, doing the jobs of ${s.jobStreams!.toFixed(2)} work streams; good catalog picks by stream job ${s.jobPicks!.toFixed(2)}${s.jobErrors ? `; ${s.jobErrors} more whose jobs judgement failed` : ''}`);
    }
    // A held-out person's error can name them: only that it happened is shown.
    for (const attempt of run.attempts.filter((a) => a.benchError)) out.push(attempt.heldout ? `- a held-out generation #${attempt.rep}: bench error` : `- ${attempt.persona}${(attempt.seat ?? 1) > 1 ? `/s${attempt.seat}` : ''} #${attempt.rep}: ${attempt.benchError}`);
  }
  return out;
}
