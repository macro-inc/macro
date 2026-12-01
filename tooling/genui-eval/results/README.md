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
