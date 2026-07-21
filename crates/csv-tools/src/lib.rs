//! CSV profiling: stream a file once and produce per-column statistics —
//! inferred type, null counts, cardinality, and numeric summaries.

mod profile;

pub use profile::{profile_file, profile_reader, render_profiles, ColumnProfile};
