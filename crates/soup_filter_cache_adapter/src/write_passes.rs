//! The projection passes of one network write, reading storage once.

use crate::mail::ProjectionError;
use crate::{SoupFilterCacheAdapterError, WriteResponse, mail, notifications, properties};
use cache_core::engine::{Engine, PassReadSet, PassReads};
use cache_core::predicate::{PredicateIndexStorage, ProjectionMutation};
use cache_core::store::{DurableRead, WritePosition};
use predicate_index::Token;

/// Why the projection passes of a write failed.
#[derive(Debug, thiserror::Error)]
pub enum WritePassError<E: std::error::Error + 'static> {
    /// The notification pass.
    #[error(transparent)]
    Notification(SoupFilterCacheAdapterError),
    /// The Mail or property pass.
    #[error(transparent)]
    Projection(ProjectionError<E>),
}

/// Runs the notification pass (when `reuse_stored_identity`), then the Mail
/// and property passes over `response`, after `projections`, all at once. The
/// passes read storage, each key once, and the engine keeps what they read for
/// the write that follows, so that write does not read it again.
pub async fn write_passes<S>(
    engine: &mut Engine<S>,
    response: &WriteResponse<'_>,
    reuse_stored_identity: bool,
    projections: Vec<ProjectionMutation>,
) -> Result<Vec<ProjectionMutation>, WritePassError<S::Error>>
where
    S: PredicateIndexStorage,
    for<'a> PassReads<'a, S>: DurableRead<Error = S::Error>,
{
    let mut passes = WritePasses::new(reuse_stored_identity, projections);
    loop {
        if let WritePassStep::Done(projections) = passes.advance(engine, response, false).await? {
            return Ok(projections);
        }
    }
}

#[derive(Clone, Copy)]
enum Pass {
    Notifications,
    Mail,
    Properties,
}

/// What [`WritePasses::step`] did.
pub enum WritePassStep {
    /// One pass ran; the host may run reads before the next step.
    Pending,
    /// The last pass ran, and the engine keeps what the passes read.
    Done(Vec<ProjectionMutation>),
}

/// After this many restarts the passes run as they did before reading once:
/// each pass reads storage for itself, all in one step, and nothing is kept,
/// so another connection that keeps committing cannot keep a write waiting.
const MAX_RESTARTS: u32 = 2;

/// [`write_passes`] one pass at a time, so a host can run reads between
/// passes. A key is read from storage once for all the passes, which equals
/// reading it again in each pass only while storage commits nothing. So the
/// passes take [`cache_core::store::Storage::write_position`] before their
/// first read and again after each step, and start over when it moved.
pub struct WritePasses {
    reuse_stored_identity: bool,
    given: Vec<ProjectionMutation>,
    projections: Vec<ProjectionMutation>,
    next: Option<Pass>,
    reads: PassReadSet,
    /// Where storage stood before the first read, once a pass has started.
    position: Option<WritePosition>,
    restarts: u32,
}

impl WritePasses {
    /// The passes of one write, after `projections`.
    pub fn new(reuse_stored_identity: bool, projections: Vec<ProjectionMutation>) -> Self {
        Self {
            reuse_stored_identity,
            given: projections.clone(),
            projections,
            next: Some(Self::first(reuse_stored_identity)),
            reads: PassReadSet::default(),
            position: None,
            restarts: 0,
        }
    }

    /// How many times a moved position started the passes over.
    pub fn restarts(&self) -> u32 {
        self.restarts
    }

    fn first(reuse_stored_identity: bool) -> Pass {
        if reuse_stored_identity {
            Pass::Notifications
        } else {
            Pass::Mail
        }
    }

    /// Runs the next pass over `response`, the same response every step.
    /// Storage without a position runs every pass in this one step, since no
    /// step could tell whether what earlier passes read still holds.
    pub async fn step<S>(
        &mut self,
        engine: &mut Engine<S>,
        response: &WriteResponse<'_>,
    ) -> Result<WritePassStep, WritePassError<S::Error>>
    where
        S: PredicateIndexStorage,
        for<'a> PassReads<'a, S>: DurableRead<Error = S::Error>,
    {
        self.advance(engine, response, true).await
    }

    /// One pass, or with `one` false every pass left, then the position check.
    async fn advance<S>(
        &mut self,
        engine: &mut Engine<S>,
        response: &WriteResponse<'_>,
        one: bool,
    ) -> Result<WritePassStep, WritePassError<S::Error>>
    where
        S: PredicateIndexStorage,
        for<'a> PassReads<'a, S>: DurableRead<Error = S::Error>,
    {
        if self.restarts >= MAX_RESTARTS {
            while self.next.is_some() {
                let reads = engine.pass_reads();
                self.run(&reads, response, true).await?;
            }
            engine.keep_pass_reads(PassReadSet::default(), None);
            return Ok(WritePassStep::Done(std::mem::take(&mut self.projections)));
        }
        if self.position.is_none() {
            write_awaited_facts(engine, response, self.reuse_stored_identity).await?;
            self.position = engine.storage().write_position();
        }
        let stepping = self.position.is_some();
        let reads = engine.resume_pass_reads(std::mem::take(&mut self.reads));
        let result = self.run(&reads, response, stepping && one).await;
        self.reads = reads.finish();
        // What the passes computed so far holds only if every key they read
        // still reads the same, i.e. storage committed nothing since. That
        // goes for a pass that failed too, when storage still reports a
        // position: it may have failed on what it read before the commit.
        // Storage that stops reporting one after a failure has failed itself,
        // so its error stands (a reset request must reach the host as is).
        if stepping {
            let now = engine.storage().write_position();
            if now != self.position && (result.is_ok() || now.is_some()) {
                self.restart();
                return Ok(WritePassStep::Pending);
            }
        }
        result?;
        if self.next.is_some() {
            return Ok(WritePassStep::Pending);
        }
        engine.keep_pass_reads(std::mem::take(&mut self.reads), self.position);
        Ok(WritePassStep::Done(std::mem::take(&mut self.projections)))
    }

    fn restart(&mut self) {
        self.restarts += 1;
        self.projections = self.given.clone();
        self.next = Some(Self::first(self.reuse_stored_identity));
        self.reads = PassReadSet::default();
        self.position = None;
    }

    /// Runs one pass, or every remaining pass when `one` is false.
    async fn run<R: DurableRead>(
        &mut self,
        reads: &R,
        response: &WriteResponse<'_>,
        one: bool,
    ) -> Result<(), WritePassError<R::Error>> {
        let reuse = self.reuse_stored_identity;
        while let Some(pass) = self.next {
            match pass {
                Pass::Notifications => {
                    self.projections.extend(
                        notifications::notification_projection_updates_for(reads, response)
                            .await
                            .map_err(WritePassError::Notification)?,
                    );
                    self.next = Some(Pass::Mail);
                }
                Pass::Mail => {
                    self.projections.extend(
                        mail::projection_updates_for_response(reads, response, reuse)
                            .await
                            .map_err(WritePassError::Projection)?,
                    );
                    self.next = Some(Pass::Properties);
                }
                Pass::Properties => {
                    self.projections = properties::augment_authoritative_response(
                        reads,
                        response,
                        reuse,
                        std::mem::take(&mut self.projections),
                    )
                    .await
                    .map_err(WritePassError::Projection)?;
                    self.next = None;
                }
            }
            if one {
                break;
            }
        }
        Ok(())
    }
}

/// Writes the Mail attachment facts storage still writes into what it stored
/// before it had them, when `response` is a canonical Mail first page whose
/// filter reads them: reconciliation reads that page as evidence of what
/// every thread in its window holds, so each must hold its facts first. It
/// runs before the passes read anything, and costs nothing once the facts
/// are written.
async fn write_awaited_facts<S>(
    engine: &Engine<S>,
    response: &WriteResponse<'_>,
    reuse_stored_identity: bool,
) -> Result<(), WritePassError<S::Error>>
where
    S: PredicateIndexStorage,
    for<'a> PassReads<'a, S>: DurableRead<Error = S::Error>,
{
    if !reuse_stored_identity || response.operation() != Some("Soup") {
        return Ok(());
    }
    let attribute = Token::new(item_filter_index::mail::ATTACHMENT_ATTRIBUTE).map_err(|error| {
        WritePassError::Projection(SoupFilterCacheAdapterError(error.to_string()).into())
    })?;
    if !engine.storage().backfilling(&attribute)
        || !mail::reconciliation::first_page_awaits_backfill(
            &engine.pass_reads(),
            response.variables(),
            response.data(),
        )
        .await
        .map_err(WritePassError::Projection)?
    {
        return Ok(());
    }
    finish_backfill(engine.storage(), &attribute)
        .map_err(|error| WritePassError::Projection(ProjectionError::Storage(error)))
}

/// Writes every batch of `attribute` left, in a span that records how many
/// there were, or the error.
#[tracing::instrument(
    name = "graphql_cache.attachment_facts.finish",
    skip_all,
    fields(graphql_cache.attachment_facts.batches = tracing::field::Empty),
    err
)]
fn finish_backfill<S: PredicateIndexStorage>(
    storage: &S,
    attribute: &Token,
) -> Result<(), S::Error> {
    let batches = storage.finish_backfill(attribute)?;
    tracing::Span::current().record("graphql_cache.attachment_facts.batches", batches);
    Ok(())
}
