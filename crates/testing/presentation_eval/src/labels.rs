//! The judge's hand-labelled sample: edits with a person's verdict, to measure
//! how often the judge agrees. Each item is a corpus deck plus the edit
//! operations that make the "after" deck, so the sample needs no binary
//! fixtures: some ops come from real passing runs, some break a slide on
//! purpose (overflow, off-slide, unreadable text).

use crate::cases::DeckSource;
use crate::judge::{Changed, IssueKind, Verdict, changed_slides, judge};
use pptx_engine::font::FontDb;
use pptx_engine::{EditOp, Presentation};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod test;

/// The labelled sample file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelSet {
    /// The items.
    pub items: Vec<Labelled>,
}

/// One labelled edit.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Labelled {
    /// Unique id.
    pub id: String,
    /// Corpus path of the original deck.
    pub deck: String,
    /// What the user asked for.
    pub instruction: String,
    /// The edit, as EditPresentation operations.
    pub ops: Vec<EditOp>,
    /// The person's verdict, given from the renders before the judge ran.
    pub label: Verdict,
    /// What is wrong, for a fail.
    #[serde(default)]
    pub kinds: Vec<IssueKind>,
    /// Why, in a few words.
    #[serde(default)]
    pub note: String,
}

/// `judge/labels.json` next to this crate.
pub fn labels_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("judge/labels.json")
}

/// Loads the labelled sample.
pub fn load_labels() -> anyhow::Result<LabelSet> {
    let path = labels_path();
    let text = std::fs::read_to_string(&path)
        .map_err(|e| anyhow::anyhow!("reading {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("parsing {}: {e}", path.display()))
}

/// The item's original and edited decks.
pub fn decks(item: &Labelled, source: &DeckSource) -> anyhow::Result<(Vec<u8>, Vec<u8>)> {
    let before = source.read(&item.deck)?;
    let mut pres = Presentation::open(before.clone())?;
    pres.apply(&item.ops, FontDb::global())
        .map_err(|e| anyhow::anyhow!("{}: applying the ops: {e}", item.id))?;
    let after = pres.save()?;
    Ok((before, after))
}

/// Writes each item's changed slides, before and after, as PNGs into `dir`
/// (`<id>-<slide>-before.png`, `-after.png`), for labelling by eye.
pub fn write_renders(dir: &Path, filter: Option<&str>) -> anyhow::Result<usize> {
    let source = DeckSource::from_env();
    std::fs::create_dir_all(dir)?;
    let mut written = 0;
    for item in load_labels()?
        .items
        .iter()
        .filter(|i| filter.is_none_or(|f| i.id.contains(f)))
    {
        let (before, after) = decks(item, &source)?;
        let mut before_deck = Presentation::open(before.clone())?;
        let mut after_deck = Presentation::open(after.clone())?;
        for Changed {
            after: number,
            before: original,
        } in changed_slides(&before, &after)?
        {
            if let Some(original) = original {
                let png = before_deck
                    .render_slide(original - 1, 800, FontDb::global())
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .to_png();
                std::fs::write(dir.join(format!("{}-{number}-before.png", item.id)), png)?;
            }
            let png = after_deck
                .render_slide(number - 1, 800, FontDb::global())
                .map_err(|e| anyhow::anyhow!("{e}"))?
                .to_png();
            std::fs::write(dir.join(format!("{}-{number}-after.png", item.id)), png)?;
            written += 1;
        }
    }
    Ok(written)
}

/// One item: the label and what the judge said.
#[derive(Clone, Debug, Serialize)]
pub struct Agreement {
    /// Item id.
    pub id: String,
    /// The person's verdict.
    pub label: Verdict,
    /// The judge's, when it gave one.
    pub judge: Option<Verdict>,
    /// The judge's error, when it gave none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Dollars.
    pub cost_usd: f64,
}

/// Agreement over a sample.
#[derive(Clone, Debug, Serialize)]
pub struct AgreementReport {
    /// The judge's model.
    pub model: String,
    /// Items.
    pub items: Vec<Agreement>,
    /// Share of items where the judge gave the label's verdict (an error
    /// counts as disagreement).
    pub agreement: f64,
    /// Cohen's kappa over the items the judge answered.
    pub kappa: f64,
    /// Dollars, total.
    pub cost_usd: f64,
}

/// Cohen's kappa for two raters' pass/fail verdicts.
pub fn kappa(pairs: &[(Verdict, Verdict)]) -> f64 {
    if pairs.is_empty() {
        return 0.0;
    }
    let n = pairs.len() as f64;
    let agree = pairs.iter().filter(|(a, b)| a == b).count() as f64 / n;
    let pass = |pick: fn(&(Verdict, Verdict)) -> Verdict| {
        pairs.iter().filter(|p| pick(p) == Verdict::Pass).count() as f64 / n
    };
    let (a, b) = (pass(|p| p.0), pass(|p| p.1));
    let chance = a * b + (1.0 - a) * (1.0 - b);
    if (1.0 - chance).abs() < f64::EPSILON {
        return if agree == 1.0 { 1.0 } else { 0.0 };
    }
    (agree - chance) / (1.0 - chance)
}

/// Runs the judge over the labelled sample.
pub async fn agreement(model: &str, filter: Option<&str>) -> anyhow::Result<AgreementReport> {
    let source = DeckSource::from_env();
    let mut items = Vec::new();
    for item in load_labels()?
        .items
        .into_iter()
        .filter(|i| filter.is_none_or(|f| i.id.contains(f)))
    {
        let (before, after) = decks(&item, &source)?;
        let judgement = judge(model, &item.instruction, &before, &after).await;
        let verdict = judgement.verdict();
        eprintln!(
            "{} {} label {:?} judge {} (${:.4}){}",
            if verdict == Some(item.label) {
                "agree"
            } else {
                "DIFFER"
            },
            item.id,
            item.label,
            verdict.map_or_else(|| "error".to_owned(), |v| format!("{v:?}")),
            judgement.cost_usd.unwrap_or(0.0),
            judgement
                .answer
                .iter()
                .flat_map(|a| &a.issues)
                .map(|i| format!(" [slide {} {:?}: {}]", i.slide, i.kind, i.note))
                .chain(judgement.error.iter().map(|e| format!(" error: {e}")))
                .collect::<String>()
        );
        items.push(Agreement {
            id: item.id,
            label: item.label,
            judge: verdict,
            error: judgement.error,
            cost_usd: judgement.cost_usd.unwrap_or(0.0),
        });
    }
    let answered: Vec<(Verdict, Verdict)> = items
        .iter()
        .filter_map(|i| i.judge.map(|j| (i.label, j)))
        .collect();
    let agreed = items.iter().filter(|i| i.judge == Some(i.label)).count();
    let report = AgreementReport {
        model: model.to_owned(),
        agreement: if items.is_empty() {
            0.0
        } else {
            agreed as f64 / items.len() as f64
        },
        kappa: kappa(&answered),
        cost_usd: items.iter().map(|i| i.cost_usd).sum(),
        items,
    };
    eprintln!(
        "{model}: agreement {agreed}/{} ({:.0}%), kappa {:.2}, ${:.3}",
        report.items.len(),
        report.agreement * 100.0,
        report.kappa,
        report.cost_usd
    );
    Ok(report)
}
