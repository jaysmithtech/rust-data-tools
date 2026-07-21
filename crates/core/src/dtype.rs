/// Logical data types for tabular values, ordered roughly by specificity.
/// Inference starts at `Null` and widens via [`DType::unify`] as values are seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DType {
    /// No non-empty values seen yet.
    Null,
    Bool,
    Int,
    Float,
    /// ISO-8601 calendar date (YYYY-MM-DD).
    Date,
    String,
}

impl DType {
    /// Infer the type of a single raw cell.
    pub fn infer(raw: &str) -> DType {
        let s = raw.trim();
        if s.is_empty() {
            return DType::Null;
        }
        if s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("false") {
            return DType::Bool;
        }
        if s.parse::<i64>().is_ok() {
            return DType::Int;
        }
        if is_plain_float(s) {
            return DType::Float;
        }
        if is_iso_date(s) {
            return DType::Date;
        }
        DType::String
    }

    /// Widen two observed types to the narrowest type that holds both.
    pub fn unify(self, other: DType) -> DType {
        use DType::*;
        match (self, other) {
            (Null, x) | (x, Null) => x,
            (a, b) if a == b => a,
            (Int, Float) | (Float, Int) => Float,
            _ => String,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            DType::Null => "null",
            DType::Bool => "bool",
            DType::Int => "int",
            DType::Float => "float",
            DType::Date => "date",
            DType::String => "string",
        }
    }

    pub fn is_numeric(&self) -> bool {
        matches!(self, DType::Int | DType::Float)
    }
}

/// f64::parse accepts "inf", "NaN", etc. — only treat digit-shaped input as a float.
fn is_plain_float(s: &str) -> bool {
    s.parse::<f64>().is_ok()
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+' | b'e' | b'E'))
}

fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infer_basic_types() {
        assert_eq!(DType::infer(""), DType::Null);
        assert_eq!(DType::infer("  "), DType::Null);
        assert_eq!(DType::infer("true"), DType::Bool);
        assert_eq!(DType::infer("FALSE"), DType::Bool);
        assert_eq!(DType::infer("42"), DType::Int);
        assert_eq!(DType::infer("-7"), DType::Int);
        assert_eq!(DType::infer("49.99"), DType::Float);
        assert_eq!(DType::infer("1e5"), DType::Float);
        assert_eq!(DType::infer("2023-01-15"), DType::Date);
        assert_eq!(DType::infer("Alice"), DType::String);
    }

    #[test]
    fn float_parse_rejects_word_forms() {
        assert_eq!(DType::infer("inf"), DType::String);
        assert_eq!(DType::infer("NaN"), DType::String);
    }

    #[test]
    fn unify_widens() {
        assert_eq!(DType::Null.unify(DType::Int), DType::Int);
        assert_eq!(DType::Int.unify(DType::Int), DType::Int);
        assert_eq!(DType::Int.unify(DType::Float), DType::Float);
        assert_eq!(DType::Float.unify(DType::Int), DType::Float);
        assert_eq!(DType::Int.unify(DType::Date), DType::String);
        assert_eq!(DType::Bool.unify(DType::String), DType::String);
    }
}
