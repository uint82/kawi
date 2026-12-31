use std::path::Path;

use super::case::CaseFailure;

pub fn print_failure(file: &Path, case: &str, failure: &CaseFailure) {
    println!("FAIL {} - {case}", file.display());
    match (failure.step, failure.action) {
        (Some(step), Some(action)) => {
            println!("  step {step} ({action}): {}", failure.message);
        }
        _ => println!("  {}", failure.message),
    }
    if let Some(status) = failure.status.as_ref() {
        println!("  plugin status: {status:?}");
    }
    if !failure.logs.is_empty() {
        println!("  recent logs:");
        for line in &failure.logs {
            println!("    {line}");
        }
    }
}

pub fn print_summary(passed: usize, failed: usize, remaining: usize) {
    if failed == 0 {
        println!("test result: ok. {passed} passed");
    } else {
        println!("test result: FAILED. {passed} passed, {failed} failed, {remaining} remaining");
    }
}
