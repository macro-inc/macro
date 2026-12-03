//! Resolve the race between observing another holder and registering a waiter.
use super::*;

pub(in crate::domain::service) async fn resolve<C, CF, W, WF>(
    claim: C,
    wait: W,
) -> Result<TeamClaim>
where
    C: Fn() -> CF,
    CF: Future<Output = Result<TeamClaim>>,
    W: Fn(Uuid) -> WF,
    WF: Future<Output = Result<bool>>,
{
    for _ in 0..3 {
        let found = claim().await?;
        let TeamClaim::Waiting { holder } = found else {
            return Ok(found);
        };
        match wait(holder).await {
            Ok(true) => return Ok(found),
            // The holder moved meanwhile, or its row stayed busy past the
            // wait's bound: claim again.
            Ok(false) | Err(ImportError::LedgerBusy) => {}
            Err(error) => return Err(error),
        }
    }
    Err(ImportError::NotReady(
        "The team's import kept changing. Plan again to retry this object.",
    ))
}

#[cfg(test)]
mod test;
