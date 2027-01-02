use anyhow::Result;

use super::behavior;
use super::cancel;
use super::large;
use super::observation;

pub fn run() -> Result<()> {
    behavior::run()?;
    observation::run()?;
    large::run()?;
    let metrics = cancel::measure_all()?;
    metrics.assert_within_limit()?;
    println!(
        "formatter validation: cancellations passed (edit={:.3}ms close={:.3}ms switch={:.3}ms replace={:.3}ms)",
        crate::metrics::millis(metrics.edit),
        crate::metrics::millis(metrics.close),
        crate::metrics::millis(metrics.switch),
        crate::metrics::millis(metrics.replace),
    );
    Ok(())
}
