//! Parse SQL files (CREATE TABLE/VIEW ... AS, INSERT INTO ... SELECT) and
//! build a table dependency graph with a topological build order.

use rtools_core::{Result, ToolError};
use sqlparser::ast::{Query, SetExpr, Statement, TableFactor, TableWithJoins};
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Text,
    Dot,
}

/// The target table and its source dependencies extracted from one statement.
struct Dep {
    target: String,
    sources: Vec<String>,
}

/// Dependency graph: edge `source -> target` means the source must be built
/// before the target (the target reads from the source).
pub struct DepGraph {
    edges: BTreeMap<String, BTreeSet<String>>,
    tables: BTreeSet<String>,
}

/// Parse all SQL under `path` (a file or directory) and build the graph.
/// Unreadable or unparseable files are reported to stderr and skipped.
pub fn build_graph(path: &Path) -> Result<DepGraph> {
    let sql_files = collect_sql_files(path);
    if sql_files.is_empty() {
        return Err(ToolError::InvalidInput(format!(
            "no .sql files found at {}",
            path.display()
        )));
    }

    let mut deps: Vec<Dep> = Vec::new();
    for path in &sql_files {
        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("warning: could not read {}: {}", path.display(), e);
                continue;
            }
        };

        let dialect = GenericDialect {};
        let statements = match Parser::parse_sql(&dialect, &content) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("warning: parse error in {}: {}", path.display(), e);
                continue;
            }
        };

        for stmt in statements {
            deps.extend(extract_deps(&stmt));
        }
    }

    Ok(graph_from_deps(&deps))
}

pub fn render(graph: &DepGraph, format: OutputFormat) -> String {
    match format {
        OutputFormat::Text => render_text(graph),
        OutputFormat::Dot => render_dot(graph),
    }
}

fn graph_from_deps(deps: &[Dep]) -> DepGraph {
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut tables: BTreeSet<String> = BTreeSet::new();

    for dep in deps {
        tables.insert(dep.target.clone());
        for src in &dep.sources {
            tables.insert(src.clone());
            edges.entry(src.clone()).or_default().insert(dep.target.clone());
        }
        edges.entry(dep.target.clone()).or_default();
    }

    DepGraph { edges, tables }
}

fn collect_sql_files(path: &Path) -> Vec<PathBuf> {
    if path.is_file() {
        return vec![path.to_path_buf()];
    }
    WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext.eq_ignore_ascii_case("sql"))
                .unwrap_or(false)
        })
        .map(|e| e.into_path())
        .collect()
}

/// Extract dependencies from a single SQL statement.
fn extract_deps(stmt: &Statement) -> Vec<Dep> {
    match stmt {
        // CREATE TABLE t [AS SELECT ... FROM sources]
        Statement::CreateTable { name, query, .. } => {
            let target = name.to_string().to_lowercase();
            let sources = query.as_ref().map(|q| tables_from_query(q)).unwrap_or_default();
            vec![Dep { target, sources }]
        }
        // CREATE VIEW v AS SELECT ... FROM sources
        Statement::CreateView { name, query, .. } => {
            let target = name.to_string().to_lowercase();
            let sources = tables_from_query(query);
            vec![Dep { target, sources }]
        }
        // INSERT INTO t SELECT ... FROM sources
        Statement::Insert { table_name, source, .. } => {
            let target = table_name.to_string().to_lowercase();
            match source {
                Some(src) => vec![Dep { target, sources: tables_from_query(src) }],
                None => vec![],
            }
        }
        _ => vec![],
    }
}

/// Recursively extract all table names referenced in a query.
/// Tables read inside CTE bodies count as sources; the CTE names themselves
/// are query-local and are excluded.
fn tables_from_query(query: &Query) -> Vec<String> {
    let mut tables = Vec::new();
    let mut cte_names: Vec<String> = Vec::new();

    if let Some(with) = &query.with {
        for cte in &with.cte_tables {
            cte_names.push(cte.alias.name.value.to_lowercase());
            tables.extend(tables_from_query(&cte.query));
        }
    }

    tables_from_set_expr(&query.body, &mut tables);

    tables.retain(|t| !cte_names.contains(t));
    tables.sort();
    tables.dedup();
    tables
}

fn tables_from_set_expr(expr: &SetExpr, out: &mut Vec<String>) {
    match expr {
        SetExpr::Select(select) => {
            for twj in &select.from {
                tables_from_twj(twj, out);
            }
        }
        SetExpr::Query(q) => {
            out.extend(tables_from_query(q));
        }
        SetExpr::SetOperation { left, right, .. } => {
            tables_from_set_expr(left, out);
            tables_from_set_expr(right, out);
        }
        _ => {}
    }
}

fn tables_from_twj(twj: &TableWithJoins, out: &mut Vec<String>) {
    table_from_factor(&twj.relation, out);
    for join in &twj.joins {
        table_from_factor(&join.relation, out);
    }
}

fn table_from_factor(factor: &TableFactor, out: &mut Vec<String>) {
    match factor {
        TableFactor::Table { name, .. } => {
            out.push(name.to_string().to_lowercase());
        }
        TableFactor::Derived { subquery, .. } => {
            out.extend(tables_from_query(subquery));
        }
        TableFactor::NestedJoin { table_with_joins, .. } => {
            tables_from_twj(table_with_joins, out);
        }
        _ => {}
    }
}

/// Topological sort (Kahn's algorithm). Returns sorted order, or the nodes
/// stuck in a cycle on failure.
fn topo_sort(graph: &DepGraph) -> std::result::Result<Vec<String>, Vec<String>> {
    let mut in_degree: HashMap<&str, usize> = HashMap::new();
    for t in &graph.tables {
        in_degree.insert(t, 0);
    }
    for targets in graph.edges.values() {
        for t in targets {
            *in_degree.entry(t).or_insert(0) += 1;
        }
    }

    let mut queue: VecDeque<&str> = {
        let mut v: Vec<&str> = in_degree
            .iter()
            .filter(|(_, &deg)| deg == 0)
            .map(|(&node, _)| node)
            .collect();
        v.sort();
        v.into_iter().collect()
    };

    let mut order = Vec::new();
    let mut visited = HashSet::new();

    while let Some(node) = queue.pop_front() {
        order.push(node.to_string());
        visited.insert(node);
        if let Some(neighbors) = graph.edges.get(node) {
            let mut next: Vec<&str> = Vec::new();
            for n in neighbors {
                let deg = in_degree.get_mut(n.as_str()).unwrap();
                *deg -= 1;
                if *deg == 0 {
                    next.push(n);
                }
            }
            next.sort();
            for n in next {
                queue.push_back(n);
            }
        }
    }

    if order.len() == graph.tables.len() {
        Ok(order)
    } else {
        let cycle: Vec<String> = graph
            .tables
            .iter()
            .filter(|t| !visited.contains(t.as_str()))
            .cloned()
            .collect();
        Err(cycle)
    }
}

fn render_text(graph: &DepGraph) -> String {
    let mut out = String::new();
    out.push_str("=== Table Dependencies ===\n\n");

    // Invert: for each table, what does it depend on?
    let mut depends_on: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for t in &graph.tables {
        depends_on.insert(t, BTreeSet::new());
    }
    for (src, targets) in &graph.edges {
        for t in targets {
            depends_on.entry(t).or_default().insert(src);
        }
    }

    for (table, sources) in &depends_on {
        if sources.is_empty() {
            out.push_str(&format!("{table}  (no dependencies)\n"));
        } else {
            let src_list: Vec<&str> = sources.iter().copied().collect();
            out.push_str(&format!("{table}  <-  {}\n", src_list.join(", ")));
        }
    }

    out.push_str("\n=== Topological Order ===\n\n");
    match topo_sort(graph) {
        Ok(order) => {
            for (i, table) in order.iter().enumerate() {
                out.push_str(&format!("  {}. {}\n", i + 1, table));
            }
        }
        Err(cycle) => {
            out.push_str(&format!("Cycle detected involving: {}\n", cycle.join(", ")));
        }
    }
    out
}

fn render_dot(graph: &DepGraph) -> String {
    let mut out = String::new();
    out.push_str("digraph dependencies {\n");
    out.push_str("  rankdir=LR;\n");
    out.push_str("  node [shape=box];\n");
    for (src, targets) in &graph.edges {
        for t in targets {
            out.push_str(&format!("  \"{}\" -> \"{}\";\n", src, t));
        }
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph_from_sql(sql: &str) -> DepGraph {
        let dialect = GenericDialect {};
        let statements = Parser::parse_sql(&dialect, sql).expect("test SQL should parse");
        let deps: Vec<Dep> = statements.iter().flat_map(extract_deps).collect();
        graph_from_deps(&deps)
    }

    #[test]
    fn create_table_as_select_edges() {
        let g = graph_from_sql(
            "CREATE TABLE summary AS SELECT * FROM events e JOIN users u ON e.uid = u.id;",
        );
        assert!(g.edges["events"].contains("summary"));
        assert!(g.edges["users"].contains("summary"));
    }

    #[test]
    fn topo_order_respects_dependencies() {
        let g = graph_from_sql(
            "CREATE TABLE a (id INT);
             CREATE TABLE b AS SELECT * FROM a;
             CREATE VIEW c AS SELECT * FROM b;",
        );
        let order = topo_sort(&g).unwrap();
        let pos = |t: &str| order.iter().position(|x| x == t).unwrap();
        assert!(pos("a") < pos("b"));
        assert!(pos("b") < pos("c"));
    }

    #[test]
    fn cte_sources_counted_but_cte_names_excluded() {
        let g = graph_from_sql(
            "CREATE TABLE report AS
             WITH recent AS (SELECT * FROM events WHERE ts > 0)
             SELECT * FROM recent;",
        );
        assert!(g.tables.contains("events"), "table inside CTE body is a source");
        assert!(!g.tables.contains("recent"), "CTE name is not a real table");
        assert!(g.edges["events"].contains("report"));
    }

    #[test]
    fn cycle_detected() {
        let g = graph_from_sql(
            "INSERT INTO a SELECT * FROM b;
             INSERT INTO b SELECT * FROM a;",
        );
        assert!(topo_sort(&g).is_err());
    }
}
