//! The ledger's metrics (usage metering spec, Telemetry): events and money
//! per SKU and pool, replays and failures, so a day's billing can be watched
//! without reading the table.

use opentelemetry::{KeyValue, global};

use usage_ledger_core::models::{RecordError, RecordedUsage, Sku};

/// How one record ended, as the `outcome` attribute.
fn outcome(recorded: &Result<RecordedUsage, RecordError>) -> &'static str {
    match recorded {
        Ok(usage) if usage.replayed => "replayed",
        Ok(_) => "recorded",
        Err(RecordError::InvalidInput(_)) => "invalid_input",
        Err(RecordError::UnknownSku(_)) => "unknown_sku",
        Err(RecordError::Unpriced { .. }) => "unpriced",
        Err(RecordError::Conflict) => "conflict",
        Err(RecordError::Storage(_)) => "storage_failed",
    }
}

/// Count one record (`usage_ledger.records`, by SKU and outcome) and, for a
/// new event, its money (`usage_ledger.cost_micros` and
/// `usage_ledger.price_micros`, by SKU, pool and whether it is billed).
pub(super) fn recorded(sku: Sku, recorded: &Result<RecordedUsage, RecordError>) {
    let meter = global::meter("usage_ledger");
    meter.u64_counter("usage_ledger.records").build().add(
        1,
        &[
            KeyValue::new("sku", sku.as_str()),
            KeyValue::new("outcome", outcome(recorded)),
        ],
    );
    let Ok(usage) = recorded else {
        return;
    };
    if usage.replayed {
        return;
    }
    // Money is never negative (a CHECK on usage_event), so its magnitude is
    // the amount.
    let pool: &'static str = usage.pool.into();
    let attributes = [
        KeyValue::new("sku", sku.as_str()),
        KeyValue::new("pool", pool),
        KeyValue::new("billable", usage.billable),
    ];
    meter
        .u64_counter("usage_ledger.cost_micros")
        .build()
        .add(usage.cost_micros.unsigned_abs(), &attributes);
    meter
        .u64_counter("usage_ledger.price_micros")
        .build()
        .add(usage.price_micros.unsigned_abs(), &attributes);
}
