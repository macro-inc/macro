//! The render judge: a vision model looks at the slides a run changed, before
//! and after, and says whether the result looks right for the instruction.
//! It sees what the deterministic checks can't (overflow the outline misses,
//! overlap, contrast, a slide that ignores the deck's look) and runs only on
//! runs whose checks passed.

use crate::host::EvalHost;
use crate::run::{Billed, Tally, cost};
use agent::{
    AgentLoop, GeminiReplaySession, ImageMediaType, Message, OneOrMany, StreamPart, UserContent,
    is_gemini_model,
};
use ai_toolset::{AsyncToolCollection, ToolSet};
use ai_usage::{AiFeature, UsageContext};
use futures::StreamExt;
use pptx_engine::Presentation;
use pptx_engine::font::FontDb;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The judge's model unless `--judge-model` says otherwise: the cheapest
/// vision model priced in `run.rs`.
pub const DEFAULT_JUDGE_MODEL: &str = "google/gemini-3.8-flash";

/// Most slides one judgement looks at.
pub const MAX_JUDGED_SLIDES: usize = 6;

/// Width each slide is rendered at for the judge, in pixels.
const JUDGE_WIDTH: u32 = 800;

const JUDGE_PROMPT: &str = include_str!("judge/prompt.md");

/// Whether the edited slides look right.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The change looks right.
    Pass,
    /// Something a person would fix.
    Fail,
}

/// What is wrong with a slide.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    /// Text runs past its box or is cut off.
    Overflow,
    /// Shapes or text cover each other.
    Overlap,
    /// Something sits partly or wholly outside the slide.
    OffSlide,
    /// Text that is hard or impossible to read against its background.
    Contrast,
    /// The change ignores the deck's fonts, colors or layout.
    InconsistentStyle,
    /// The slide changed in a way the instruction did not ask for, or the
    /// asked change is missing.
    WrongChange,
    /// Anything else.
    Other,
}

/// One problem the judge saw.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Issue {
    /// 1-based slide number in the edited deck.
    pub slide: usize,
    /// What kind of problem.
    pub kind: IssueKind,
    /// A few words on it.
    #[serde(default)]
    pub note: String,
}

/// The judge's answer, as it must reply.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Answer {
    /// Overall.
    pub verdict: Verdict,
    /// Problems, empty for a pass.
    #[serde(default)]
    pub issues: Vec<Issue>,
}

/// One judgement of one run.
#[derive(Clone, Debug, Serialize)]
pub struct Judgement {
    /// The judge's model.
    pub model: String,
    /// The edited deck's slides it looked at (1-based).
    pub slides: Vec<usize>,
    /// The answer, when the reply parsed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    /// Nothing visible changed, so there was nothing to judge (no call made).
    pub skipped: bool,
    /// Why there is no answer: the call failed or the reply did not parse.
    /// Never counted as a pass.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Each model call's billed tokens.
    pub model_calls: Vec<Billed>,
    /// Dollars, when the model's price is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

impl Judgement {
    /// The verdict, when there is one.
    pub fn verdict(&self) -> Option<Verdict> {
        self.answer.as_ref().map(|a| a.verdict)
    }
}

/// A changed slide: its number in the edited deck, and in the original when
/// it was there before (a new slide has none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed {
    /// 1-based, in the edited deck.
    pub after: usize,
    /// 1-based, in the original.
    pub before: Option<usize>,
}

/// Width slides are compared at, in pixels: enough to see any visible edit.
const COMPARE_WIDTH: u32 = 240;

/// The slides of `after` that look different from `before` (new ones
/// included), matched by slide id so moves don't count. Changes nothing on
/// the slide shows (notes,
/// transitions, hiding) are left out: there is nothing to judge.
pub fn changed_slides(before: &[u8], after: &[u8]) -> anyhow::Result<Vec<Changed>> {
    let mut before_deck = Presentation::open(before.to_vec())?;
    let mut after_deck = Presentation::open(after.to_vec())?;
    let before_ids: Vec<u32> = before_deck.outline()?.slides.iter().map(|s| s.id).collect();
    let after_ids: Vec<u32> = after_deck.outline()?.slides.iter().map(|s| s.id).collect();
    let mut changed = Vec::new();
    for (index, id) in after_ids.iter().enumerate() {
        let original = before_ids.iter().position(|b| b == id);
        let same = match original {
            Some(i) => {
                render(&mut before_deck, i + 1, COMPARE_WIDTH)?
                    == render(&mut after_deck, index + 1, COMPARE_WIDTH)?
            }
            None => false,
        };
        if !same {
            changed.push(Changed {
                after: index + 1,
                before: original.map(|i| i + 1),
            });
        }
    }
    Ok(changed)
}

fn render(deck: &mut Presentation, slide: usize, width: u32) -> anyhow::Result<Vec<u8>> {
    Ok(deck
        .render_slide(slide - 1, width, FontDb::global())
        .map_err(|e| anyhow::anyhow!("rendering slide {slide}: {e}"))?
        .to_png())
}

fn png(deck: &mut Presentation, slide: usize) -> anyhow::Result<Vec<u8>> {
    render(deck, slide, JUDGE_WIDTH)
}

fn image(png: &[u8]) -> UserContent {
    use base64::Engine;
    UserContent::image_base64(
        base64::engine::general_purpose::STANDARD.encode(png),
        Some(ImageMediaType::PNG),
        None,
    )
}

/// The judge's message: the instruction, then each changed slide before and
/// after, labelled.
fn message(
    instruction: &str,
    before: &[u8],
    after: &[u8],
    changed: &[Changed],
) -> anyhow::Result<Message> {
    let mut before_deck = Presentation::open(before.to_vec())?;
    let mut after_deck = Presentation::open(after.to_vec())?;
    let shown = &changed[..changed.len().min(MAX_JUDGED_SLIDES)];
    let mut intro = format!(
        "The user asked: {instruction}\n\nThe changed slides follow, each as it was before \
         the edit (when it existed) and after."
    );
    if shown.len() < changed.len() {
        intro.push_str(&format!(
            " {} more slides changed but are not shown (slides {}); judge only the slides \
             shown, and don't count the others as missing.",
            changed.len() - shown.len(),
            changed[shown.len()..]
                .iter()
                .map(|c| c.after.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let mut parts = vec![UserContent::text(intro)];
    for slide in shown {
        match slide.before {
            Some(number) => {
                parts.push(UserContent::text(format!(
                    "Slide {} before (it was slide {number}):",
                    slide.after
                )));
                parts.push(image(&png(&mut before_deck, number)?));
            }
            None => parts.push(UserContent::text(format!(
                "Slide {} is new; there is no before.",
                slide.after
            ))),
        }
        parts.push(UserContent::text(format!("Slide {} after:", slide.after)));
        parts.push(image(&png(&mut after_deck, slide.after)?));
    }
    let content = OneOrMany::many(parts).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(Message::User { content })
}

/// Reads the judge's JSON answer out of its reply (fenced or bare).
pub fn parse_answer(reply: &str) -> Result<Answer, String> {
    let start = reply.find('{').ok_or("no JSON object in the reply")?;
    let end = reply.rfind('}').ok_or("no JSON object in the reply")?;
    let object = reply
        .get(start..=end)
        .ok_or("no JSON object in the reply")?;
    serde_json::from_str(object).map_err(|e| format!("unreadable answer: {e}"))
}

/// Judges the edit that turned `before` into `after` for `instruction`.
/// Never fails: a broken call or reply is a judgement with an error.
pub async fn judge(model: &str, instruction: &str, before: &[u8], after: &[u8]) -> Judgement {
    let mut judgement = Judgement {
        model: model.to_owned(),
        slides: Vec::new(),
        answer: None,
        skipped: false,
        error: None,
        model_calls: Vec::new(),
        cost_usd: None,
    };
    let changed = match changed_slides(before, after) {
        Ok(changed) => changed,
        Err(e) => {
            judgement.error = Some(format!("{e:#}"));
            return judgement;
        }
    };
    judgement.slides = changed
        .iter()
        .take(MAX_JUDGED_SLIDES)
        .map(|c| c.after)
        .collect();
    if changed.is_empty() {
        judgement.skipped = true;
        return judgement;
    }
    let tally = Arc::new(Tally::default());
    let reply = ask(model, instruction, before, after, &changed, tally.clone()).await;
    judgement.model_calls = tally.calls();
    judgement.cost_usd = cost(model, &judgement.model_calls);
    match reply.and_then(|text| parse_answer(&text).map_err(|e| anyhow::anyhow!(e))) {
        Ok(answer) => judgement.answer = Some(answer),
        Err(e) => judgement.error = Some(format!("{e:#}")),
    }
    judgement
}

async fn ask(
    model: &str,
    instruction: &str,
    before: &[u8],
    after: &[u8],
    changed: &[Changed],
    tally: Arc<Tally>,
) -> anyhow::Result<String> {
    let message = message(instruction, before, after, changed)?;
    let mut agent_loop = AgentLoop::new(tally)
        .with_model(model)
        .with_max_turns(1)
        .with_genai_telemetry(false);
    if is_gemini_model(model) {
        agent_loop = agent_loop.with_gemini_replay(GeminiReplaySession::new(Vec::new()), None)?;
    }
    let tools: Arc<dyn ToolSet<EvalHost> + Send + Sync> =
        Arc::new(AsyncToolCollection::<EvalHost>::new());
    let usage = UsageContext::new(AiFeature::Chat, EvalHost::user());
    let host = EvalHost::with_deck(after.to_vec());
    let mut session = agent_loop
        .session(tools, Arc::new(host), JUDGE_PROMPT, usage)
        .await;
    let mut stream = session.send_message(vec![message]).await?;
    let mut reply = String::new();
    while let Some(part) = stream.next().await {
        if let StreamPart::Content(text) = part? {
            reply.push_str(&text);
        }
    }
    Ok(reply)
}
