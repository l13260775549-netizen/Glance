//! Sample tasks shared by previews, benchmarks and tests.
use super::{code, Language, Status, Task};
use crate::shared::i18n::DEMO_TITLES;
pub fn demo(n: usize) -> Vec<Task> {
    demo_in(n, Language::Zh)
}
pub fn demo_in(n: usize, lang: Language) -> Vec<Task> {
    (0..n)
        .map(|i| Task {
            key: code(i),
            id: format!("00000000-0000-4000-8000-{i:012}"),
            turn: format!("00000000-0000-4000-8001-{i:012}"),
            title: lang.text(DEMO_TITLES[i % DEMO_TITLES.len()]).into(),
            answering: false,
            percent: [76, 42, 89, 31, 57, 18][i % 6],
            status: [
                Status::Run,
                Status::Stuck,
                Status::Run,
                Status::Wait,
                Status::Slow,
                Status::Run,
            ][i % 6],
            quiet_s: 198,
            ended_at: 0,
            start: i as i64 + 1,
            plan: None,
            work: 6,
            project: String::new(),
        })
        .collect()
}

/// Exercise percentage, activity and approval displays without a live client.
pub fn platform_demo(lang: Language) -> Vec<Task> {
    let mut tasks = demo_in(5, lang);
    for (i, source, status, work) in [
        (1, "antigravity", Status::Run, 6),
        (2, "grok", Status::Wait, 3),
        (3, "qwen", Status::Run, 4),
        (4, "kimi", Status::Run, 2),
    ] {
        let task = &mut tasks[i];
        task.id = format!("{source}:demo");
        task.key = i.to_string();
        task.title = task.provider().expect("built-in demo provider").into();
        task.status = status;
        task.work = work;
        task.percent = 1;
        task.quiet_s = 0;
    }
    tasks
}
