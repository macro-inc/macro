# Rounds

Each round's `summary.md` holds its numbers and every failure; `views.json` is
the screenshot fixture. This file keeps what each round taught.

## Round 0: main's schema (offer `views`)

Chart was the only data widget. Claude answered most data questions with
markdown tables in prose (Sonnet presented a view in 5 of 16 session cases,
Opus 6); GPT and Gemini presented more but leaned on `md` widgets. Plans,
comparisons, meeting picks and OKRs had no fitting widget.

## Round 1: the generative-UI schema (offer `generative-ui`, feat/generative-ui 3858e3f)

Expected-widget hits rose from 44-75% to 69-94%, judge component scores from
3.1-3.7 to 3.9-4.5. Problems, most important first:

1. `present({ view: {...} })`: the description says "execution.views.present(view)
   takes its view property" and the schema's root object has a `view`
   property, so models pass the wrapper. Sonnet did it on every first
   attempt (0/11 valid first try), Opus and Gemini sometimes. Production's type
   check catches it, but each costs a tool round.
2. A decode error for an unknown widget type lists only the old types
   ("should be one of `md` ... `chart`, `container`"), so a model that wrote
   `plan` or `agenda` retries with old widgets (Gemini fell back from steps to
   timeline). The error should list every widget.
3. Nobody used `choices` for "find a time for a meeting" (0 of 8 runs): models
   list the slots in prose. Its doc comment ("only when you need the user's
   decision to continue") reads as not applying; it needs a scheduling-style
   example.
4. Programs type the numbers in rather than reading and computing them: the
   presenting program read its data in 1/13 GPT and 3/12 Opus session runs
   (Gemini 11/13). Faithfulness held in this round, but the prose around the
   view is where facts went wrong (wrong "biggest overspend", wrong growth rate).
5. Claude still writes long prose after a view (median 75-110 words, against
   15-30 for GPT and Gemini), often restating the view or adding caveats; and
   Sonnet (both surfaces) and Opus in chat skip a view for the incident
   timeline and the launch plan.

Also seen: Gemini invents widget types (`agenda`, `plan`) and writes LaTeX
(`$$ \$9 $$`) in prose tables; GPT sometimes formats money as plain numbers
instead of `format: currency`.

### Round 1 rendered (genui-web dbb53d8, desktop light and phone dark)

Rendering problems in real model output, for the web components:

1. Chart y-axis ticks repeat after compact rounding: `$1M, $1M, $1M` for 1.0M,
   1.2M and 1.4M (budget vs actual).
2. Wide tables are cut off with no sign that they scroll: on phone a 6-8
   column table shows three columns, and on desktop the OKR table's last
   column is clipped at the card edge.
3. The view's title, `md` and `timeline` widgets sit at the page's left edge
   at full width, while the new widgets are inset cards, so a mixed view is
   misaligned; `md` text is also larger than the text in the cards.
4. The comparison shows "Recommended" twice when the model sets
   `recommended: true` and a "Recommended" badge.
5. Dates are shown raw: steps print `2026-11-21`, a monthly line chart labels
   `2025-12` on phone but `Jan 1, 2026` on desktop.
6. A single stat stretches across the whole card; a progress bar repeats the
   value (`61.6%` and `62%`); a table without a title has no space above its
   header row.
7. Bar charts rotate category labels 45 degrees even with room to spare, and
   small categorical bar charts (a funnel) have no value labels, so exact
   counts can't be read.

Model-side choices visible in the shots: stats, chart and table often repeat
the same numbers; `warning` callouts carry neutral takeaways; Gemini puts
numbers in inline code in callouts; GPT puts item and date mention tags in
`md` widgets.

## Round 2: backend fixes (feat/generative-ui 060f6e6), web fixes (genui-web b5a60fc)

What the backend changed: the schema's root is the view itself and a wrapped
view is refused with how to pass it; decode problems list the offered widgets;
new guidance on choices, timeline and steps, computing numbers in the
program, short prose and callouts. The eval now takes ExecuteCode's
description, the code-mode prompt line and chat's `DisplayResults` from the
backend's own per-offer functions, and decodes with `decode_offered_view`.
Program rounds no longer count discovery calls: GPT was cut off after spending
its rounds on DescribeCodeTools (three GPT session runs re-ran with that fix).

What changed, round 1 to round 2:

- Wrapped views are gone: Sonnet's first-try valid views went from 0/11 to
  10/10. All models are now 10/10 to 15/15 first try in sessions.
- Programs read and compute their numbers: the presenting program read its
  data in GPT 1/13 to 15/15, Opus 3/12 to 11/11, Gemini 11/13 to 14/14 and
  Sonnet 4/11 to 6/10 runs.
- `choices` for the meeting time went from 0 of 8 runs to 7 of 8 (Opus in
  session still lists slots in prose).
- Expected-widget hits are 75-100% (69-94%), judge component scores
  3.9-4.7 (3.9-4.5). Median prose after a view for Opus fell from 75-110 to
  46-67 words; Sonnet is still 65-85.

Top remaining problems:

1. Claude skips the view in sessions: Sonnet presented in 10 of 16 session
   cases and Opus in 11, answering the incident timeline, week summary,
   launch plan (Sonnet) and ticket categories (Sonnet) with markdown tables
   and lists in prose, without running another program. GPT and Gemini
   presented in 14-15 of 16.
2. Claude's prose after a view is still long (Sonnet median 65-85 words)
   and is where wrong claims land ("most of the open pipeline", a 62% that
   the table says is 63%).
3. Facts invented or dropped inside widgets: Opus filled Brightwage's
   multi-state filing as "Included" in a comparison (the data never says);
   GPT shows money as plain numbers with no currency format in tables and
   wrote 818,000 for a 718,000 total.
4. Item references: GPT presents tasks as `cards` of type `document` (cards
   have no task type) and uses query `list`s for things it already holds,
   which render "0 items" when the query matches nothing.
5. Malformed calls remain rare but present: Gemini still invents widget types
   in chat (one retry), Sonnet once passed the view as a JSON string, Opus
   once gave two chart series the same name.

Rendered (desktop light, phone dark): alignment, repeated ticks, raw dates and
the duplicate badge are fixed. Still seen: phone tables show three or four
columns behind a fade; `cards` and `list` widgets sit at different widths and
offsets than the other widgets; a stat with hours shows "5.25" with no unit.

## Round 3: second backend fixes (feat/generative-ui 914c0e8), web fixes (genui-web 0d788df)

What the backend changed: firmer "present, don't write markdown" guidance,
a one-to-two-sentence takeaway, only facts from the data, currency formats,
tasks as list items (documents), crisper decode problems.

What changed, round 2 to round 3:

- Claude now presents in sessions: Sonnet 10 to 14 of 16, Opus 11 to 14 of
  16 (the incident timeline, launch plan and week summary are views now).
  Every model and surface hits an expected widget in 94-100% of cases (was
  75-100%), judge component scores 4.3-4.8 (3.9-4.7). Decode problems are
  down to one Gemini retry in 128 runs.
- Choices for the meeting time: 8 of 8 runs (7 of 8).
- Prose length barely moved: Opus median 51-65 words, Sonnet 60-80; GPT and
  Gemini grew slightly (24-36).
- Sonnet still types numbers in more often than it reads them (8 of 14).

Top remaining problems:

1. "Only facts from the data" made models drop the currency: GPT labels
   amounts "currency not specified" or even `XXX`, and Opus says the currency
   is unknown, when the rows carry plain numbers (as most real data does).
   Faithfulness scores for GPT fell to 3.9 in sessions. The guidance should
   allow the workspace's currency (or USD) for money columns.
2. Prose after the view still carries the wrong claims: Sonnet gave the date
   range as Nov 11 to Dec 1 and named Engineering the biggest overrun
   (Marketing is), Opus said volume rose every week (it fell in week 3). The
   view's numbers are right; the sentence around it is computed by eye.
3. Timelines copy raw chat lines as event titles ("Found it:", "I am IC")
   with authors in the description, instead of summarizing each event.
4. No model used a donut or area chart: shares of a whole (ticket
   categories) got horizontal bars every time.
5. Small polish: ISO day labels on 21-bar charts clutter the axis; Gemini
   invented a `calendar_agenda` widget once; Opus once wrote LaTeX in chat
   prose; steps repeat their status as the description ("In progress").

Rendered (genui-web 0d788df): wide tables stack into one card per row on phone, cards and
lists line up with the other widgets, bar charts label values (long category
labels are cut on phone: "Checkout launches..."). The judge marks
tasks shown as `document` list items as wrong, but that is the backend's
intended representation.

Eight views that together show every new widget (all session unless noted):

| case | model | shows |
|---|---|---|
| budget-vs-actual | opus-5.5 | stats, horizontal grouped bars, table |
| pipeline-by-stage | sonnet-5.5 | stats, bar chart with value labels, table |
| mrr-trend | sonnet-5.5 | stats with sparkline and progress, line with goal |
| vendor-compare | opus-5.5 | comparison with recommended option |
| meeting-time | opus-5.5 | choices with a typed answer |
| launch-plan | sonnet-5.5 | warning callout, steps with statuses |
| ticket-categories | gemini-4-hydrogen | stats, horizontal bars |
| incident-timeline | gpt-6-astra (chat) | stats, timeline |

## Round 4: third backend fixes (feat/generative-ui 5c2f0aa), web 90b31a4

What the backend changed: money defaults to USD, claims stated in prose are
computed in the program, timeline titles summarize, guidance for donut, area
and bar vs line, step descriptions that don't repeat the status.

What changed, round 3 to round 4:

- Currency is back: views saying the currency was unknown fell from 6 to 1,
  and GPT's money tables and charts (budget, pipeline, spend) now use the
  currency format. GPT faithfulness rose from 3.9-4.3 to 4.2.
- Timeline titles are summaries ("Root cause found", "Errors back to normal");
  the descriptions still quote the raw message.
- Expected widget 94-100% and first-try valid views stay where round 3 left
  them; Opus prose median fell to 46-58 words.

Top remaining problems:

1. Still no donut or area chart in 128 runs, even for shares of a whole.
2. Sonnet's prose after a view stays long (74-86 words), and invented claims
   move into labels: Sonnet's "will auto-renew" and "9 open deals" (10), Opus
   badging Brightwage "Fails multi-state" when the data is silent.
3. The week summary is the weakest case (judge clarity 3 for most models):
   done and open tasks share one flat list with no due order, since tasks go
   in as `document` list items.
4. GPT sometimes leaves out the chart the ask is about (MRR trend as stats
   only) and pads views with `md` caveats; its clarity is the lowest (3.9).
5. Gemini invents a widget type in the chat week summary every round
   (`agenda`, `calendar_agenda`) and retries once.

Final screenshots (all four device and theme combinations) are of the eight
views in `RESULTS.md`.
