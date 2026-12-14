#![recursion_limit = "256"]
//! Starts the agent harness service; see the library for what it is.

use macro_entrypoint::MacroEntrypoint;

/// glibc malloc spreads allocations over per-thread arenas and gives memory
/// back to the system only from the top of each heap, and tokio frees a value
/// on whichever worker held it last. Whole-log reads, folds and reattach
/// bursts churn large buffers across workers, so freed memory stays resident
/// as fragmentation. mimalloc returns freed blocks to the page they came from.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // rmcp logs every request it receives at debug and trace; an MCP Events
    // subscribe carries the subscriber's signing secret in its params. rig
    // (targets `rig::*` and its crate's `rig_core::*`) dumps whole provider
    // requests and responses at trace: prompts, tool results and Gemini 4's
    // private thought signatures, which `agent_loop` refuses to send while
    // such a dump would be recorded.
    let entrypoint = MacroEntrypoint::default()
        .quiet_dependency_debug_logs(&["rmcp", "rig", "rig_core"])
        .drop_dependency_callsites(agent_harness_service::DROPPED_RMCP_CALLSITES)
        .init();
    let result = agent_harness_service::run().await;
    entrypoint.shutdown();
    result
}
