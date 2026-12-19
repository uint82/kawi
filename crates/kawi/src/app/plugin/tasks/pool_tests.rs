use super::*;
use kawi_task::ParserSpec;
use std::sync::mpsc;

fn spec() -> TaskSpec {
    TaskSpec {
        name: "shared".to_string(),
        command: "sh".to_string(),
        args: vec!["-c".to_string(), "sleep 1".to_string()],
        cwd: None,
        env: Default::default(),
        parser: ParserSpec::None,
    }
}

#[test]
fn refuses_a_task_when_the_shared_pool_is_full() {
    let pool = ProcessPool::new(1);
    let _held = pool.acquire("demo").expect("pool slot");
    let mut manager = PluginTaskManager::default();
    manager.set_pool(pool);
    let (wake, _) = mpsc::channel();
    let error = manager
        .start("demo", &spec(), &std::env::temp_dir(), wake)
        .unwrap_err();
    assert_eq!(error.code, TASK_LIMIT);
    assert!(error.message.contains("1 direct child"));
}
