//! Subcommand execution logic.

use rusty_brain_core::mind::Mind;
use types::ObservationType;

use crate::CliError;
use crate::output::{
    self, AskOutput, FindOutput, SearchResultJson, StatsOutput, TimelineEntryJson, TimelineOutput,
};

/// Maximum fetch size for expanding-batch type filtering to prevent
/// unbounded growth on stores with skewed type distributions.
const MAX_TYPE_FILTER_FETCH: usize = 100_000;

/// Fetch items in expanding batches until `limit` items of `filter_type` are
/// collected or the store is exhausted. Prevents silently omitting valid
/// matches that fall outside a fixed pre-filter window.
fn fetch_with_type_filter<T, F>(
    limit: usize,
    filter_type: ObservationType,
    mut fetch: F,
) -> Result<Vec<T>, CliError>
where
    T: HasObsType,
    F: FnMut(usize) -> Result<Vec<T>, CliError>,
{
    let mut fetch_size = limit.saturating_mul(10);
    loop {
        let batch = fetch(fetch_size)?;
        let batch_len = batch.len();
        let filtered: Vec<T> = batch
            .into_iter()
            .filter(|item| *item.obs_type() == filter_type)
            .collect();
        if filtered.len() >= limit || batch_len < fetch_size || fetch_size >= MAX_TYPE_FILTER_FETCH
        {
            return Ok(filtered.into_iter().take(limit).collect());
        }
        fetch_size = fetch_size.saturating_mul(2).min(MAX_TYPE_FILTER_FETCH);
    }
}

trait HasObsType {
    fn obs_type(&self) -> &ObservationType;
}

impl HasObsType for rusty_brain_core::mind::MemorySearchResult {
    fn obs_type(&self) -> &ObservationType {
        &self.obs_type
    }
}

impl HasObsType for rusty_brain_core::mind::TimelineEntry {
    fn obs_type(&self) -> &ObservationType {
        &self.obs_type
    }
}

pub fn run_find(
    mind: &Mind,
    pattern: &str,
    limit: usize,
    type_filter: Option<ObservationType>,
    json: bool,
) -> Result<(), CliError> {
    if pattern.is_empty() {
        return Err(CliError::EmptyPattern);
    }

    let output_results: Vec<SearchResultJson> = if let Some(ref t) = type_filter {
        let collected =
            fetch_with_type_filter(limit, *t, |size| Ok(mind.search(pattern, Some(size))?))?;
        collected.iter().map(Into::into).collect()
    } else {
        let results = mind.search(pattern, Some(limit))?;
        results.iter().take(limit).map(Into::into).collect()
    };

    let find_output = FindOutput {
        count: output_results.len(),
        results: output_results,
    };

    if json {
        output::print_json(&find_output)
    } else {
        output::print_find_human(&find_output);
        Ok(())
    }
}

pub fn run_ask(mind: &Mind, question: &str, json: bool) -> Result<(), CliError> {
    let answer = mind.ask(question)?;

    let ask_output = match answer {
        Some(text) => AskOutput {
            answer: text,
            has_results: true,
        },
        None => AskOutput {
            answer: "No relevant memories found for your question.".to_string(),
            has_results: false,
        },
    };

    if json {
        output::print_json(&ask_output)
    } else {
        output::print_ask_human(&ask_output);
        Ok(())
    }
}

pub fn run_stats(mind: &Mind, json: bool) -> Result<(), CliError> {
    let stats = mind.stats()?;
    let stats_output = StatsOutput::from(&stats);

    if json {
        output::print_json(&stats_output)
    } else {
        output::print_stats_human(&stats_output);
        Ok(())
    }
}

pub fn run_timeline(
    mind: &Mind,
    limit: usize,
    type_filter: Option<ObservationType>,
    oldest_first: bool,
    json: bool,
) -> Result<(), CliError> {
    // reverse=true for default newest-first; reverse=false for oldest-first
    let output_entries: Vec<TimelineEntryJson> = if let Some(ref t) = type_filter {
        let collected =
            fetch_with_type_filter(limit, *t, |size| Ok(mind.timeline(size, !oldest_first)?))?;
        collected.iter().map(Into::into).collect()
    } else {
        let entries = mind.timeline(limit, !oldest_first)?;
        entries.iter().take(limit).map(Into::into).collect()
    };

    let timeline_output = TimelineOutput {
        count: output_entries.len(),
        entries: output_entries,
    };

    if json {
        output::print_json(&timeline_output)
    } else {
        output::print_timeline_human(&timeline_output);
        Ok(())
    }
}
