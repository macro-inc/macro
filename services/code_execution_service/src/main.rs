use macro_entrypoint::MacroEntrypoint;

fn main() -> Result<(), rootcause::Report> {
    // Before anything starts a process that could inherit it: the socket to
    // the spawner (PID 1), the only process here with a capability, which
    // starts every sandbox. This process holds none.
    code_execution_sandbox::spawn::claim_spawner();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let entrypoint = MacroEntrypoint::default().init();
        let result = code_execution_service::run().await;
        entrypoint.shutdown();
        result
    })
}
