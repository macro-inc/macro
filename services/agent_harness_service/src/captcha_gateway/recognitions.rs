//! Reading one CAPTCHA image for an agent teammate's fallback solver: a
//! reCAPTCHA tile grid, a slider or rotate puzzle, or text. CapSolver only
//! reads the image; the agent clicks or drags on its page itself.
//! [`Recognitions`] takes each from its solver run, records it under its
//! `recognizeId` in the recognitions ledger (idempotency and the per-agent
//! concurrency cap, shared by every replica), sends it, polls it if CapSolver
//! did not answer at once, and bills an answered one.

use std::sync::Arc;

use ai_usage_core::UsageRecorder;
use base64::Engine;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;
use tracing::{Instrument, Span};
use uuid::Uuid;

use super::solves::{
    self, Billed, CaptchaSolver, Created, InvalidChallenge, KeyBlock, Polled, SolveLimits,
    SolverError, TaskId, VendorErrorKind,
};
use crate::anthropic_gateway::brain::BrainCaller;
use crate::solver_runs::{
    BudgetLimit, LedgerError, RecognitionClaim, RecognitionClaimed, RecognitionLedger, RunRefusal,
    SolverRunId,
};

/// Longest `question`: a reCAPTCHA target id or a short English prompt.
const MAX_QUESTION_CHARS: usize = 256;
/// Longest `module` name.
const MAX_MODULE_CHARS: usize = 64;
/// How many times a finished recognition's outcome is written.
const FINISH_TRIES: usize = 3;

/// What the fallback solver asks CapSolver to read. Its `Debug` shows only
/// its kind: never an image or a question.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Recognition {
    /// Which tiles of a reCAPTCHA grid show `question`: reCAPTCHA's own
    /// target id (`/m/01bjv`) or its English text.
    RecaptchaTiles {
        image: String,
        question: String,
        grid: TileGrid,
    },
    /// A puzzle CapSolver's `module` reads (`slider_1`, `rotate_1`, ...).
    Vision {
        module: String,
        image: String,
        image_background: Option<String>,
        question: Option<String>,
    },
    /// The text in an image; `module` picks CapSolver's model (`common`,
    /// `number`, ...).
    ImageToText {
        image: String,
        module: Option<String>,
    },
}

impl std::fmt::Debug for Recognition {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self {
            Self::RecaptchaTiles { .. } => RecognitionKind::RecaptchaTiles,
            Self::Vision { .. } => RecognitionKind::Vision,
            Self::ImageToText { .. } => RecognitionKind::ImageToText,
        };
        write!(formatter, "Recognition::{kind:?}(..)")
    }
}

/// A reCAPTCHA image grid's shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, strum::IntoStaticStr)]
pub(crate) enum TileGrid {
    #[serde(rename = "3x3")]
    #[strum(serialize = "3x3")]
    ThreeByThree,
    #[serde(rename = "4x4")]
    #[strum(serialize = "4x4")]
    FourByFour,
}

impl TileGrid {
    fn tiles(self) -> u8 {
        match self {
            Self::ThreeByThree => 9,
            Self::FourByFour => 16,
        }
    }
}

/// A recognition's kind; its string form is the wire `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "camelCase")]
pub(crate) enum RecognitionKind {
    RecaptchaTiles,
    Vision,
    ImageToText,
}

impl RecognitionKind {
    /// CapSolver's task type name.
    pub(crate) fn task_type(self) -> &'static str {
        match self {
            Self::RecaptchaTiles => "ReCaptchaV2Classification",
            Self::Vision => "VisionEngine",
            Self::ImageToText => "ImageToTextTask",
        }
    }

    /// The `ai_pricing` row an answered recognition is billed at.
    pub(crate) fn pricing_model(self) -> &'static str {
        match self {
            Self::RecaptchaTiles => "capsolver-recaptcha-classification",
            Self::Vision => "capsolver-vision-engine",
            Self::ImageToText => "capsolver-image-to-text",
        }
    }
}

/// Why a recognition can't be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum InvalidRecognition {
    #[error("pageUrl must be an absolute http(s) URL")]
    PageUrl,
    #[error("image and imageBackground must be non-empty base64, without a data: prefix")]
    Image,
    #[error("question must be set, and at most {MAX_QUESTION_CHARS} characters")]
    Question,
    #[error("module must be 1 to {MAX_MODULE_CHARS} letters, digits or _")]
    Module,
}

/// A recognition checked for sending: its page reduced to scheme, host and
/// path, its images base64, its strings bounded. Its `Debug` leaves out the
/// page's path.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct RecognitionTask {
    pub(crate) recognition: Recognition,
    pub(crate) kind: RecognitionKind,
    pub(crate) page_url: String,
    /// The page's host, the only part of it telemetry records.
    pub(crate) host: String,
    /// The images' decoded size, which telemetry records in their place.
    pub(crate) image_bytes: usize,
}

impl std::fmt::Debug for RecognitionTask {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RecognitionTask")
            .field("kind", &self.kind)
            .field("host", &self.host)
            .field("image_bytes", &self.image_bytes)
            .finish_non_exhaustive()
    }
}

impl RecognitionTask {
    pub(crate) fn new(
        mut page_url: String,
        recognition: Recognition,
    ) -> Result<Self, InvalidRecognition> {
        let host = solves::scrub_page_url(&mut page_url).map_err(|error| match error {
            InvalidChallenge::PageUrl | InvalidChallenge::SiteKey | InvalidChallenge::TooLong => {
                InvalidRecognition::PageUrl
            }
        })?;
        let (kind, images, question, module) = match &recognition {
            Recognition::RecaptchaTiles {
                image, question, ..
            } => (
                RecognitionKind::RecaptchaTiles,
                [Some(image), None],
                Some(question),
                None,
            ),
            Recognition::Vision {
                module,
                image,
                image_background,
                question,
            } => (
                RecognitionKind::Vision,
                [Some(image), image_background.as_ref()],
                question.as_ref(),
                Some(module),
            ),
            Recognition::ImageToText { image, module } => (
                RecognitionKind::ImageToText,
                [Some(image), None],
                None,
                module.as_ref(),
            ),
        };

        let mut image_bytes = 0;
        for image in images.into_iter().flatten() {
            image_bytes += decoded_len(image).ok_or(InvalidRecognition::Image)?;
        }
        if let Some(question) = question {
            let chars = question.trim().chars().count();
            if chars == 0 || chars > MAX_QUESTION_CHARS {
                return Err(InvalidRecognition::Question);
            }
        }
        if let Some(module) = module {
            let valid = (1..=MAX_MODULE_CHARS).contains(&module.len())
                && module
                    .chars()
                    .all(|letter| letter.is_ascii_alphanumeric() || letter == '_');
            if !valid {
                return Err(InvalidRecognition::Module);
            }
        }

        Ok(Self {
            recognition,
            kind,
            page_url,
            host,
            image_bytes,
        })
    }

    /// The vendor's answer, if it is one this task can be: the kind it
    /// asked for, tiles inside its grid (sorted, each once), a puzzle reading
    /// or text. A wrong kind or a tile off the grid is the vendor breaking
    /// its contract; an empty reading is the vendor not reading the image.
    pub(crate) fn checked(
        &self,
        answer: RecognitionAnswer,
    ) -> Result<RecognitionAnswer, SolverError> {
        match (&self.recognition, answer) {
            (
                Recognition::RecaptchaTiles { grid, .. },
                RecognitionAnswer::RecaptchaTiles { mut tiles },
            ) => {
                if tiles.iter().any(|tile| *tile >= grid.tiles()) {
                    tracing::warn!(
                        grid = <&'static str>::from(grid),
                        "capsolver marked a tile off the grid"
                    );
                    return Err(SolverError::Vendor(VendorErrorKind::Unavailable));
                }
                tiles.sort_unstable();
                tiles.dedup();
                Ok(RecognitionAnswer::RecaptchaTiles { tiles })
            }
            (
                Recognition::Vision { .. },
                RecognitionAnswer::Vision {
                    distance: None,
                    angle: None,
                    bounding_box: None,
                },
            ) => {
                tracing::warn!("capsolver read no distance, angle or box");
                Err(SolverError::Unsolvable)
            }
            (
                Recognition::Vision { .. },
                RecognitionAnswer::Vision {
                    bounding_box: Some(bounding_box),
                    ..
                },
            ) if bounding_box.len() != 4 => {
                tracing::warn!(
                    coordinates = bounding_box.len(),
                    "capsolver answered a box without four coordinates"
                );
                Err(SolverError::Vendor(VendorErrorKind::Unavailable))
            }
            (Recognition::Vision { .. }, answer @ RecognitionAnswer::Vision { .. }) => Ok(answer),
            (Recognition::ImageToText { .. }, RecognitionAnswer::ImageToText { text }) => {
                if text.trim().is_empty() {
                    Err(SolverError::Unsolvable)
                } else {
                    Ok(RecognitionAnswer::ImageToText { text })
                }
            }
            (
                Recognition::RecaptchaTiles { .. }
                | Recognition::Vision { .. }
                | Recognition::ImageToText { .. },
                RecognitionAnswer::RecaptchaTiles { .. }
                | RecognitionAnswer::Vision { .. }
                | RecognitionAnswer::ImageToText { .. },
            ) => {
                tracing::warn!("capsolver answered another kind of recognition");
                Err(SolverError::Vendor(VendorErrorKind::Unavailable))
            }
        }
    }
}

/// How many bytes `image` decodes to, when it is standard base64 with no
/// `data:` prefix and not empty.
fn decoded_len(image: &str) -> Option<usize> {
    base64::engine::general_purpose::STANDARD
        .decode(image)
        .ok()
        .map(|bytes| bytes.len())
        .filter(|len| *len > 0)
}

/// What CapSolver read; the `answer` of a `recognized` outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum RecognitionAnswer {
    /// The tiles that show the object: 0-based, row-major.
    RecaptchaTiles {
        tiles: Vec<u8>,
    },
    /// What the module reads: a slider's distance in pixels, a rotation's
    /// angle in degrees, or a box `[x1, y1, x2, y2]`.
    Vision {
        #[serde(skip_serializing_if = "Option::is_none")]
        distance: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        angle: Option<f64>,
        #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
        bounding_box: Option<Vec<f64>>,
    },
    ImageToText {
        text: String,
    },
}

/// A task CapSolver answered, read as its kind: an unreadable answer is
/// still an answered (and charged) task.
pub(crate) type ReadAnswer = Result<RecognitionAnswer, SolverError>;

/// What `/brain/captcha/recognize` answers; a finished one is stored as JSON
/// and replayed, whole, for a repeated `recognizeId`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum RecognizeOutcome {
    Recognized {
        task_id: TaskId,
        answer: RecognitionAnswer,
    },
    /// CapSolver could not read the image; nothing is charged.
    Unrecognized,
    BudgetExceeded {
        limit: BudgetLimit,
    },
    VendorError {
        kind: VendorErrorKind,
    },
}

impl RecognizeOutcome {
    /// The span's `captcha.outcome`.
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Recognized { .. } => "recognized",
            Self::Unrecognized => "unrecognized",
            Self::BudgetExceeded { .. } => "budget_exceeded",
            Self::VendorError { .. } => "vendor_error",
        }
    }
}

impl From<SolverError> for RecognizeOutcome {
    fn from(error: SolverError) -> Self {
        match error {
            SolverError::Unsolvable | SolverError::TimedOut => Self::Unrecognized,
            SolverError::Vendor(kind) => Self::VendorError { kind },
            SolverError::Unreachable => Self::VendorError {
                kind: VendorErrorKind::Unavailable,
            },
        }
    }
}

/// Why a recognition was refused without an outcome.
#[derive(Debug, thiserror::Error)]
pub(crate) enum RecognizeRefused {
    #[error("this recognizeId belongs to another agent or run")]
    OtherAgent,
    #[error("this recognizeId is still being recognized")]
    InProgress,
    #[error("{}", .0.message())]
    Run(RunRefusal),
    #[error(transparent)]
    Ledger(#[from] LedgerError),
}

/// Recognizes images for agents, once per `recognizeId`.
pub(crate) struct Recognitions<Solver> {
    solver: Arc<Solver>,
    ledger: Arc<dyn RecognitionLedger>,
    recorder: Arc<dyn UsageRecorder>,
    limits: SolveLimits,
    key_block: KeyBlock,
    /// Where the recognitions run, so shutdown waits for the ones under way.
    tasks: tokio_util::task::TaskTracker,
}

impl<Solver: CaptchaSolver> Recognitions<Solver> {
    pub(crate) fn new(
        solver: Arc<Solver>,
        ledger: Arc<dyn RecognitionLedger>,
        recorder: Arc<dyn UsageRecorder>,
        limits: SolveLimits,
        key_block: KeyBlock,
        tasks: tokio_util::task::TaskTracker,
    ) -> Self {
        Self {
            solver,
            ledger,
            recorder,
            limits,
            key_block,
            tasks,
        }
    }

    /// Recognize `task` for `agent` on `run`, or answer what the first
    /// request with this `recognize_id` got. Like a solve, it runs on its own
    /// task, so a caller that hangs up neither cancels it nor skips its
    /// usage, and refusals are not recorded.
    pub(crate) async fn recognize(
        &self,
        agent: &BrainCaller,
        run: SolverRunId,
        recognize_id: Uuid,
        task: RecognitionTask,
        span: &Span,
    ) -> Result<RecognizeOutcome, RecognizeRefused> {
        let claim = RecognitionClaim {
            recognize_id,
            run,
            agent: agent.user_id.clone(),
            kind: task.kind,
            concurrent: self.limits.recognize_concurrent,
            abandoned_after: self.limits.recognition_abandoned_after(),
            key_blocked: self.key_block.is_blocked(),
        };

        let (sender, receiver) = tokio::sync::oneshot::channel();
        let solver = Arc::clone(&self.solver);
        let ledger = Arc::clone(&self.ledger);
        let recorder = Arc::clone(&self.recorder);
        let limits = self.limits;
        let key_block = self.key_block.clone();
        let recognize_span = span.clone();
        let caller = agent.clone();
        self.tasks.spawn(
            async move {
                let answer = match ledger.claim_recognition(&claim).await {
                    Err(error) => Err(RecognizeRefused::Ledger(error)),
                    Ok(RecognitionClaimed::New) => {
                        let Ran {
                            outcome,
                            task_id,
                            answered,
                        } = run_recognition(solver.as_ref(), &task, limits, &recognize_span).await;
                        key_block.note(match outcome {
                            RecognizeOutcome::VendorError { kind } => Some(kind),
                            _ => None,
                        });
                        // A repeat replays the kept outcome, so keeping it is
                        // worth a few tries.
                        for _ in 0..FINISH_TRIES {
                            match ledger
                                .finish_recognition(
                                    recognize_id,
                                    &outcome,
                                    task_id.as_ref().map(TaskId::as_str),
                                )
                                .await
                            {
                                Ok(()) => break,
                                Err(error) => tracing::error!(
                                    error = ?error,
                                    "the recognition's outcome was not recorded"
                                ),
                            }
                        }
                        // CapSolver charges every answer, even one this
                        // gateway could not use.
                        if let (true, Some(task_id)) = (answered, &task_id) {
                            solves::bill(
                                recorder,
                                limits.charge_users,
                                &caller,
                                run,
                                Billed {
                                    pricing_model: task.kind.pricing_model(),
                                    task_type: task.kind.task_type(),
                                    task_id,
                                },
                            )
                            .await;
                        }
                        Ok(outcome)
                    }
                    Ok(RecognitionClaimed::Finished(outcome)) => Ok(outcome),
                    Ok(RecognitionClaimed::InProgress) => Err(RecognizeRefused::InProgress),
                    Ok(RecognitionClaimed::OtherAgent) => Err(RecognizeRefused::OtherAgent),
                    Ok(RecognitionClaimed::BudgetExceeded(limit)) => {
                        Ok(RecognizeOutcome::BudgetExceeded { limit })
                    }
                    Ok(RecognitionClaimed::KeyBlocked) => Ok(RecognizeOutcome::VendorError {
                        kind: VendorErrorKind::KeyBlocked,
                    }),
                    Ok(RecognitionClaimed::Refused(refusal)) => Err(RecognizeRefused::Run(refusal)),
                };
                let _ = sender.send(answer);
            }
            .instrument(span.clone()),
        );
        // The task always sends an answer; a dropped sender means it died.
        receiver.await.unwrap_or(Ok(RecognizeOutcome::VendorError {
            kind: VendorErrorKind::Unavailable,
        }))
    }
}

/// What running a recognition came to.
struct Ran {
    outcome: RecognizeOutcome,
    /// CapSolver's task, once one was created.
    task_id: Option<TaskId>,
    /// Whether CapSolver answered, and so charged, the task.
    answered: bool,
}

/// Create the recognition; when CapSolver didn't answer it at once, poll it
/// every `poll_interval` until it is decided or `recognize_wait` has passed
/// since the start. Running out of time is the vendor being unavailable, not
/// an image it couldn't read.
async fn run_recognition<Solver: CaptchaSolver>(
    solver: &Solver,
    task: &RecognitionTask,
    limits: SolveLimits,
    span: &Span,
) -> Ran {
    let deadline = Instant::now() + limits.recognize_wait;
    let out_of_time = RecognizeOutcome::VendorError {
        kind: VendorErrorKind::Unavailable,
    };
    let unanswered = |outcome: RecognizeOutcome, task_id: Option<TaskId>| Ran {
        outcome,
        task_id,
        answered: false,
    };
    let task_id = match tokio::time::timeout_at(deadline, solver.create_recognition(task)).await {
        Err(_) => return unanswered(out_of_time, None),
        Ok(Err(error)) => return unanswered(error.into(), None),
        Ok(Ok(Created::Ready(task_id, answer))) => {
            span.record("captcha.task_id", task_id.as_str());
            return recognized(task, task_id, answer);
        }
        Ok(Ok(Created::Pending(task_id))) => task_id,
    };
    span.record("captcha.task_id", task_id.as_str());

    let mut polls: u32 = 0;
    loop {
        let next = Instant::now() + limits.poll_interval;
        if next >= deadline {
            span.record("captcha.polls", polls);
            return unanswered(out_of_time, Some(task_id));
        }
        tokio::time::sleep_until(next).await;

        polls += 1;
        let polled =
            tokio::time::timeout_at(deadline, solver.recognition_result(task, &task_id)).await;
        span.record("captcha.polls", polls);
        match polled {
            Err(_) => return unanswered(out_of_time, Some(task_id)),
            Ok(Ok(Polled::Pending)) => {}
            Ok(Ok(Polled::Ready(answer))) => return recognized(task, task_id, answer),
            Ok(Err(
                SolverError::Unreachable | SolverError::Vendor(VendorErrorKind::RateLimited),
            )) => {}
            Ok(Err(error)) => return unanswered(error.into(), Some(task_id)),
        }
    }
}

/// An answered task's outcome: its answer, if the task can use it.
fn recognized(task: &RecognitionTask, task_id: TaskId, answer: ReadAnswer) -> Ran {
    let outcome = match answer.and_then(|answer| task.checked(answer)) {
        Ok(answer) => RecognizeOutcome::Recognized {
            task_id: task_id.clone(),
            answer,
        },
        Err(error) => error.into(),
    };
    Ran {
        outcome,
        task_id: Some(task_id),
        answered: true,
    }
}
