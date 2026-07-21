use rtools_core::display::render_table;
use rtools_core::{DType, Result, ToolError};
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Stop tracking exact cardinality past this many distinct values so memory
/// stays bounded on high-cardinality columns.
const DISTINCT_CAP: usize = 50_000;

/// Final per-column statistics from one streaming pass over the data.
#[derive(Debug)]
pub struct ColumnProfile {
    pub name: String,
    pub dtype: DType,
    /// Total rows seen (including nulls).
    pub rows: u64,
    pub nulls: u64,
    /// Exact distinct count of non-null values, unless capped.
    pub distinct: usize,
    pub distinct_capped: bool,
    /// Numeric aggregates, present when the column unifies to int/float.
    pub num_min: Option<f64>,
    pub num_max: Option<f64>,
    pub num_mean: Option<f64>,
    /// Lexicographic min/max of the raw values (meaningful for dates/strings).
    pub text_min: Option<String>,
    pub text_max: Option<String>,
}

/// Running accumulator for one column.
struct ColumnAcc {
    name: String,
    dtype: DType,
    rows: u64,
    nulls: u64,
    distinct: HashSet<String>,
    distinct_capped: bool,
    num_min: f64,
    num_max: f64,
    num_sum: f64,
    num_count: u64,
    text_min: Option<String>,
    text_max: Option<String>,
}

impl ColumnAcc {
    fn new(name: String) -> Self {
        ColumnAcc {
            name,
            dtype: DType::Null,
            rows: 0,
            nulls: 0,
            distinct: HashSet::new(),
            distinct_capped: false,
            num_min: f64::INFINITY,
            num_max: f64::NEG_INFINITY,
            num_sum: 0.0,
            num_count: 0,
            text_min: None,
            text_max: None,
        }
    }

    fn update(&mut self, raw: &str) {
        self.rows += 1;
        let value = raw.trim();
        if value.is_empty() {
            self.nulls += 1;
            return;
        }

        self.dtype = self.dtype.unify(DType::infer(value));

        if !self.distinct_capped {
            if self.distinct.len() >= DISTINCT_CAP && !self.distinct.contains(value) {
                self.distinct_capped = true;
            } else {
                self.distinct.insert(value.to_string());
            }
        }

        if let Ok(n) = value.parse::<f64>() {
            if n < self.num_min {
                self.num_min = n;
            }
            if n > self.num_max {
                self.num_max = n;
            }
            self.num_sum += n;
            self.num_count += 1;
        }

        match &self.text_min {
            Some(m) if value >= m.as_str() => {}
            _ => self.text_min = Some(value.to_string()),
        }
        match &self.text_max {
            Some(m) if value <= m.as_str() => {}
            _ => self.text_max = Some(value.to_string()),
        }
    }

    fn finish(self) -> ColumnProfile {
        let numeric = self.dtype.is_numeric() && self.num_count > 0;
        ColumnProfile {
            name: self.name,
            dtype: self.dtype,
            rows: self.rows,
            nulls: self.nulls,
            distinct: self.distinct.len(),
            distinct_capped: self.distinct_capped,
            num_min: numeric.then(|| self.num_min),
            num_max: numeric.then(|| self.num_max),
            num_mean: numeric.then(|| self.num_sum / self.num_count as f64),
            text_min: self.text_min,
            text_max: self.text_max,
        }
    }
}

pub fn profile_file(path: &Path, delimiter: u8) -> Result<Vec<ColumnProfile>> {
    let file = File::open(path)?;
    profile_reader(file, delimiter)
}

/// Profile CSV data from any reader. The first record is taken as the header.
/// Rows shorter than the header are padded with nulls; longer rows are an error.
pub fn profile_reader<R: Read>(reader: R, delimiter: u8) -> Result<Vec<ColumnProfile>> {
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(reader);

    let headers = rdr
        .headers()
        .map_err(|e| ToolError::Parse(format!("could not read header: {e}")))?
        .clone();

    let mut accs: Vec<ColumnAcc> = headers
        .iter()
        .map(|h| ColumnAcc::new(h.trim().to_string()))
        .collect();

    for (i, record) in rdr.records().enumerate() {
        let record = record.map_err(|e| ToolError::Parse(format!("row {}: {e}", i + 2)))?;
        if record.len() > accs.len() {
            return Err(ToolError::Parse(format!(
                "row {}: {} fields, but header has {}",
                i + 2,
                record.len(),
                accs.len()
            )));
        }
        for (col, acc) in accs.iter_mut().enumerate() {
            acc.update(record.get(col).unwrap_or(""));
        }
    }

    Ok(accs.into_iter().map(ColumnAcc::finish).collect())
}

/// Render profiles as an aligned text table.
pub fn render_profiles(profiles: &[ColumnProfile]) -> String {
    let headers = [
        "column", "type", "rows", "nulls", "null%", "distinct", "min", "max", "mean",
    ];
    let rows: Vec<Vec<String>> = profiles
        .iter()
        .map(|p| {
            let null_pct = if p.rows == 0 {
                0.0
            } else {
                100.0 * p.nulls as f64 / p.rows as f64
            };
            let distinct = if p.distinct_capped {
                format!("{}+", p.distinct)
            } else {
                p.distinct.to_string()
            };
            let (min, max) = if p.dtype.is_numeric() {
                (fmt_opt_num(p.num_min), fmt_opt_num(p.num_max))
            } else {
                (
                    p.text_min.clone().unwrap_or_default(),
                    p.text_max.clone().unwrap_or_default(),
                )
            };
            vec![
                p.name.clone(),
                p.dtype.name().to_string(),
                p.rows.to_string(),
                p.nulls.to_string(),
                format!("{null_pct:.1}"),
                distinct,
                min,
                max,
                p.num_mean.map(|m| format!("{m:.2}")).unwrap_or_default(),
            ]
        })
        .collect();
    render_table(&headers, &rows)
}

fn fmt_opt_num(v: Option<f64>) -> String {
    match v {
        None => String::new(),
        Some(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", n as i64),
        Some(n) => format!("{n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(csv: &str) -> Vec<ColumnProfile> {
        profile_reader(csv.as_bytes(), b',').unwrap()
    }

    #[test]
    fn infers_types_and_counts_nulls() {
        let p = profile("id,name,score,active\n1,alice,9.5,true\n2,bob,,false\n3,,7.25,true\n");
        assert_eq!(p[0].dtype, DType::Int);
        assert_eq!(p[1].dtype, DType::String);
        assert_eq!(p[2].dtype, DType::Float);
        assert_eq!(p[3].dtype, DType::Bool);
        assert_eq!(p[1].nulls, 1);
        assert_eq!(p[2].nulls, 1);
        assert_eq!(p[0].rows, 3);
    }

    #[test]
    fn numeric_stats() {
        let p = profile("x\n1\n2\n3\n4\n");
        assert_eq!(p[0].num_min, Some(1.0));
        assert_eq!(p[0].num_max, Some(4.0));
        assert_eq!(p[0].num_mean, Some(2.5));
        assert_eq!(p[0].distinct, 4);
    }

    #[test]
    fn mixed_int_float_unifies_to_float() {
        let p = profile("x\n1\n2.5\n");
        assert_eq!(p[0].dtype, DType::Float);
    }

    #[test]
    fn short_rows_pad_with_nulls() {
        let p = profile("a,b,c\n1,2,3\n4\n");
        assert_eq!(p[2].rows, 2);
        assert_eq!(p[2].nulls, 1);
    }

    #[test]
    fn long_rows_error() {
        assert!(profile_reader("a,b\n1,2,3\n".as_bytes(), b',').is_err());
    }

    #[test]
    fn date_min_max_lexicographic() {
        let p = profile("d\n2023-05-01\n2023-01-15\n2024-02-02\n");
        assert_eq!(p[0].dtype, DType::Date);
        assert_eq!(p[0].text_min.as_deref(), Some("2023-01-15"));
        assert_eq!(p[0].text_max.as_deref(), Some("2024-02-02"));
    }
}
