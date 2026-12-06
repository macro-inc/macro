/// `delay` in whole seconds, rounded up, the unit SQS takes for message
/// delays and visibility timeouts.
pub(crate) fn whole_seconds(delay: std::time::Duration) -> i32 {
    let seconds = delay
        .as_secs()
        .saturating_add(u64::from(delay.subsec_nanos() > 0));
    i32::try_from(seconds).unwrap_or(i32::MAX)
}
