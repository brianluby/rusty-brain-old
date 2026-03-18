// Integration tests for 013-memory-commit-optimization.
//
// Tests deferred commit batching, file size reduction, flush performance,
// and crash-safety using the real MemvidStore backend.

mod common {
    include!("../common/mod.rs");
}

use rusty_brain_core::mind::Mind;
use types::ObservationType;

// =========================================================================
// T023 / SC-001: File size < 1MB for 50 observations with single commit
// =========================================================================

#[test]
fn file_size_under_1mb_for_50_observations_with_flush() {
    let (_dir, config) = common::temp_mind_config();
    let mv2_path = config.memory_path.clone();

    let mind = Mind::open(config).unwrap();

    // Store 50 observations (buffered, no commit per observation).
    for i in 0..50 {
        mind.remember(
            ObservationType::Feature,
            "Edit",
            &format!("Edited file src/module_{i}.rs"),
            Some(&format!("Content for observation {i}: some code changes")),
            None,
        )
        .unwrap();
    }

    // Single flush — one commit for all 50.
    mind.flush().unwrap();

    // Measure file size.
    let file_size = std::fs::metadata(&mv2_path)
        .expect("mv2 file should exist")
        .len();

    assert!(
        file_size < 1_000_000,
        "SC-001: file size for 50 observations should be <1MB, got {} bytes ({:.2} MB)",
        file_size,
        file_size as f64 / 1_048_576.0
    );
}

// =========================================================================
// T025 / SC-004: flush() completes in < 2 seconds for 100 observations
// =========================================================================

#[test]
fn flush_100_observations_under_2_seconds() {
    let (_dir, config) = common::temp_mind_config();

    let mind = Mind::open(config).unwrap();

    // Buffer 100 observations.
    for i in 0..100 {
        mind.remember(
            ObservationType::Feature,
            "Edit",
            &format!("Observation {i}"),
            Some(&format!("Content for obs {i}")),
            None,
        )
        .unwrap();
    }

    // Time the flush.
    let start = std::time::Instant::now();
    mind.flush().unwrap();
    let duration = start.elapsed();

    assert!(
        duration.as_secs() < 2,
        "SC-004: flush() for 100 observations should complete in <2s, took {:?}",
        duration
    );
}

// =========================================================================
// T026 / EC-1: Crash safety — unflushed observations don't corrupt file
// =========================================================================

/// EC-1: After buffering observations without flush, the .mv2 file
/// must remain openable and uncorrupted on reopen.
///
/// Note: memvid-core uses a WAL, so `put()` writes to the WAL on disk.
/// The key safety property is that the file is not corrupted, not that
/// it's byte-identical to the pre-put state.
#[test]
fn unflushed_session_leaves_file_uncorrupted() {
    let (_dir, config) = common::temp_mind_config();
    let mv2_path = config.memory_path.clone();

    // Create the mind.
    let mind = Mind::open(config).unwrap();

    // Buffer observations WITHOUT calling flush.
    for i in 0..10 {
        mind.remember(
            ObservationType::Feature,
            "Edit",
            &format!("Unflushed observation {i}"),
            Some("Content that may or may not survive WAL recovery"),
            None,
        )
        .unwrap();
    }

    // Drop the mind (simulating crash before flush).
    drop(mind);

    // The critical property: file must remain openable and uncorrupted.
    // Use open_read_only to avoid auto-recovery masking corruption.
    let config2 = types::MindConfig {
        memory_path: mv2_path,
        ..types::MindConfig::default()
    };
    let mind2 = Mind::open_read_only(config2).unwrap();
    assert!(
        mind2.is_initialized(),
        "EC-1: file must be openable (without recovery) after un-flushed session"
    );
}

// =========================================================================
// Flush then summary produces 2 commits worth of data
// =========================================================================

#[test]
fn flush_then_summary_stores_observations_and_summary() {
    let (_dir, config) = common::temp_mind_config();

    let mind = Mind::open(config).unwrap();

    // Buffer observations.
    mind.remember(
        ObservationType::Feature,
        "Edit",
        "Modified src/lib.rs",
        None,
        None,
    )
    .unwrap();
    mind.remember(
        ObservationType::Feature,
        "Write",
        "Created src/new.rs",
        None,
        None,
    )
    .unwrap();

    // Flush + summary (same pattern as stop hook).
    mind.flush().unwrap();
    mind.save_session_summary(
        vec!["Added new module".to_string()],
        vec!["src/lib.rs".to_string(), "src/new.rs".to_string()],
        "Session with 2 file changes",
    )
    .unwrap();

    // Verify all observations are searchable.
    let results = mind.search("Modified src/lib.rs", None).unwrap();
    assert!(
        !results.is_empty(),
        "flushed observation should be searchable"
    );

    // Stats should show 3 total (2 observations + 1 summary).
    let stats = mind.stats().unwrap();
    assert_eq!(stats.total_observations, 3);
    assert_eq!(stats.total_sessions, 1, "should have 1 session summary");
}
