/// Render rows as an aligned plain-text table for terminal output.
///
/// Widths are computed per column from the header and every cell.
/// Uses char counts, not display width — good enough for ASCII-ish data.
pub fn render_table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let ncols = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (i, cell) in row.iter().enumerate().take(ncols) {
            let w = cell.chars().count();
            if w > widths[i] {
                widths[i] = w;
            }
        }
    }

    let mut out = String::new();
    push_row(&mut out, headers.iter().map(|h| *h), &widths);
    let sep: Vec<String> = widths.iter().map(|w| "-".repeat(*w)).collect();
    push_row(&mut out, sep.iter().map(|s| s.as_str()), &widths);
    for row in rows {
        push_row(&mut out, row.iter().map(|c| c.as_str()), &widths);
    }
    out
}

fn push_row<'a>(out: &mut String, cells: impl Iterator<Item = &'a str>, widths: &[usize]) {
    let cells: Vec<&str> = cells.collect();
    for (i, cell) in cells.iter().enumerate() {
        let pad = widths[i].saturating_sub(cell.chars().count());
        out.push_str(cell);
        // No trailing padding on the last column.
        if i + 1 < cells.len() {
            out.push_str(&" ".repeat(pad));
            out.push_str("  ");
        }
    }
    out.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_columns() {
        let rows = vec![
            vec!["a".to_string(), "100".to_string()],
            vec!["longer".to_string(), "2".to_string()],
        ];
        let out = render_table(&["col", "n"], &rows);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "col     n");
        assert_eq!(lines[1], "------  ---");
        assert_eq!(lines[2], "a       100");
        assert_eq!(lines[3], "longer  2");
    }
}
