// Preserve the adapter-facing construction path while execution policy lives in domain.
pub use scheduled_action_core::execution::InProcessExecutor;

#[cfg(test)]
mod test;
