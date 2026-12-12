use anyhow::{Context, Result, ensure};
use petgraph::{
    Direction,
    algo::kosaraju_scc,
    graph::{DiGraph, NodeIndex},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use tree_sitter::Parser;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Format {
    Lines,
    Tokens,
    Chars,
    Json,
    Csv,
    Events,
    Rust,
    Aether,
}

#[derive(Clone, Debug)]
pub struct Unit {
    pub id: usize,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Input {
    pub format: Format,
    pub units: Vec<Unit>,
    csv_header: Option<Vec<String>>,
    json_scalar: bool,
    pub deps: Dependencies,
}

#[derive(Clone, Debug, Default)]
pub struct Dependencies {
    graph: DiGraph<(), ()>,
}

impl Dependencies {
    pub fn from_edges(size: usize, edges: &[(usize, usize)]) -> Result<Self> {
        let mut graph = DiGraph::new();
        for _ in 0..size {
            graph.add_node(());
        }
        for &(dependent, prerequisite) in edges {
            ensure!(
                dependent < size && prerequisite < size,
                "dependency index out of bounds"
            );
            graph.add_edge(NodeIndex::new(dependent), NodeIndex::new(prerequisite), ());
        }
        Ok(Self { graph })
    }

    pub(crate) fn has_edges(&self) -> bool {
        self.graph.edge_count() != 0
    }

    pub fn valid(&self, units: &[Unit]) -> bool {
        if !self.has_edges() {
            return true;
        }
        let ids: HashSet<_> = units.iter().map(|u| u.id).collect();
        self.graph.edge_indices().all(|edge| {
            let (dependent, prerequisite) = self.graph.edge_endpoints(edge).unwrap();
            !ids.contains(&dependent.index()) || ids.contains(&prerequisite.index())
        })
    }

    pub fn deletion_closure(&self, removed: impl IntoIterator<Item = usize>) -> HashSet<usize> {
        let mut stack: Vec<_> = removed.into_iter().collect();
        let mut seen = HashSet::new();
        while let Some(id) = stack.pop() {
            if seen.insert(id) && id < self.graph.node_count() {
                stack.extend(
                    self.graph
                        .neighbors_directed(NodeIndex::new(id), Direction::Incoming)
                        .map(|node| node.index()),
                );
            }
        }
        seen
    }

    pub fn components(&self) -> Vec<Vec<usize>> {
        kosaraju_scc(&self.graph)
            .into_iter()
            .map(|component| component.into_iter().map(|node| node.index()).collect())
            .collect()
    }
}

impl Input {
    pub fn parse(format: Format, text: &str) -> Result<Self> {
        let mut edges = Vec::new();
        let mut csv_header = None;
        let items: Vec<String> = match format {
            Format::Lines | Format::Aether => {
                text.split_inclusive('\n').map(str::to_owned).collect()
            }
            Format::Chars => text.chars().map(|c| c.to_string()).collect(),
            Format::Tokens => {
                let pattern = regex::Regex::new(r"\s*\S+|\s+")?;
                pattern
                    .find_iter(text)
                    .map(|m| m.as_str().to_owned())
                    .collect()
            }
            Format::Events => {
                let events: Vec<Value> =
                    serde_json::from_str(text).context("expected an event array")?;
                let mut ids = HashMap::new();
                for (i, event) in events.iter().enumerate() {
                    let id = event
                        .get("id")
                        .and_then(Value::as_str)
                        .context("event id must be a string")?;
                    ensure!(
                        !id.is_empty() && ids.insert(id, i).is_none(),
                        "empty or duplicate event id {id}"
                    );
                }
                for (i, event) in events.iter().enumerate() {
                    if let Some(requires) = event.get("requires") {
                        for value in requires.as_array().context("requires must be an array")? {
                            let key = value.as_str().context("requires entries must be strings")?;
                            let &requirement = ids
                                .get(key)
                                .with_context(|| format!("unknown prerequisite {key}"))?;
                            edges.push((i, requirement));
                        }
                    }
                }
                events.iter().map(Value::to_string).collect()
            }
            Format::Json => match serde_json::from_str::<Value>(text)? {
                Value::Array(values) => values.into_iter().map(|v| v.to_string()).collect(),
                Value::Object(_) => return Ok(Self::single(format, text, true)),
                _ => return Ok(Self::single(format, text, true)),
            },
            Format::Csv => {
                let mut reader = csv::Reader::from_reader(text.as_bytes());
                let header = reader
                    .headers()?
                    .iter()
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                ensure!(!header.is_empty(), "CSV requires a header");
                csv_header = Some(header);
                reader
                    .records()
                    .map(|row| {
                        let row = row?;
                        Ok(serde_json::to_string(&row.iter().collect::<Vec<_>>())?)
                    })
                    .collect::<Result<_>>()?
            }
            Format::Rust => {
                ensure!(rust_valid(text), "input has Rust syntax errors");
                return Ok(Self::single(format, text, false));
            }
        };
        let deps = Dependencies::from_edges(items.len(), &edges)?;
        let units = items
            .into_iter()
            .enumerate()
            .map(|(id, text)| Unit { id, text })
            .collect();
        Ok(Self {
            format,
            units,
            csv_header,
            json_scalar: false,
            deps,
        })
    }

    fn single(format: Format, text: &str, json_scalar: bool) -> Self {
        Self {
            format,
            units: vec![Unit {
                id: 0,
                text: text.to_owned(),
            }],
            csv_header: None,
            json_scalar,
            deps: Dependencies::default(),
        }
    }

    pub fn render(&self, units: &[Unit]) -> Result<String> {
        match self.format {
            Format::Events => Ok(format!(
                "[{}]",
                units
                    .iter()
                    .map(|u| u.text.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            )),
            Format::Json => {
                if self.json_scalar {
                    Ok(units
                        .first()
                        .map_or_else(|| "null".to_owned(), |u| u.text.clone()))
                } else {
                    Ok(format!(
                        "[{}]",
                        units
                            .iter()
                            .map(|u| u.text.as_str())
                            .collect::<Vec<_>>()
                            .join(",")
                    ))
                }
            }
            Format::Csv => {
                let mut writer = csv::Writer::from_writer(Vec::new());
                writer.write_record(self.csv_header.as_ref().unwrap())?;
                for unit in units {
                    writer.write_record(serde_json::from_str::<Vec<String>>(&unit.text)?)?;
                }
                Ok(String::from_utf8(writer.into_inner()?)?)
            }
            _ => Ok(units.iter().map(|u| u.text.as_str()).collect()),
        }
    }

    pub fn valid(&self, units: &[Unit], text: &str) -> bool {
        self.deps.valid(units)
            && match self.format {
                Format::Rust => rust_valid(text),
                _ => true,
            }
    }
}

fn rust_tree(source: &str) -> Option<tree_sitter::Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .ok()?;
    parser.parse(source, None)
}

pub fn rust_valid(source: &str) -> bool {
    rust_tree(source).is_some_and(|tree| !tree.root_node().has_error())
}

pub fn rust_edits(source: &str) -> Vec<String> {
    fn visit(node: tree_sitter::Node<'_>, source: &str, out: &mut Vec<String>) {
        if matches!(
            node.kind(),
            "function_item"
                | "const_item"
                | "use_declaration"
                | "let_declaration"
                | "expression_statement"
        ) {
            out.push(format!(
                "{}{}",
                &source[..node.start_byte()],
                &source[node.end_byte()..]
            ));
        }
        if matches!(
            node.kind(),
            "binary_expression" | "call_expression" | "unary_expression"
        ) {
            out.push(format!(
                "{}0{}",
                &source[..node.start_byte()],
                &source[node.end_byte()..]
            ));
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            visit(child, source, out);
        }
    }
    let mut out = Vec::new();
    if let Some(tree) = rust_tree(source) {
        visit(tree.root_node(), source, &mut out);
    }
    out
}

pub fn json_edits(value: &Value, out: &mut Vec<Value>) {
    match value {
        Value::Array(items) => {
            for index in 0..items.len() {
                let mut candidate = items.clone();
                candidate.remove(index);
                out.push(Value::Array(candidate));
                let mut nested = Vec::new();
                json_edits(&items[index], &mut nested);
                for replacement in nested {
                    let mut candidate = items.clone();
                    candidate[index] = replacement;
                    out.push(Value::Array(candidate));
                }
            }
        }
        Value::Object(items) => {
            for (key, child) in items {
                let mut candidate = items.clone();
                candidate.remove(key);
                out.push(Value::Object(candidate));
                let mut nested = Vec::new();
                json_edits(child, &mut nested);
                for replacement in nested {
                    let mut candidate = items.clone();
                    candidate.insert(key.clone(), replacement);
                    out.push(Value::Object(candidate));
                }
            }
        }
        Value::String(s) if !s.is_empty() => out.push(Value::String(String::new())),
        Value::Number(_) if value != &serde_json::json!(0) => out.push(serde_json::json!(0)),
        Value::Bool(true) => out.push(Value::Bool(false)),
        _ => {}
    }
}

pub fn edit_candidates(format: Format, text: &str) -> Result<Vec<String>> {
    Ok(match format {
        Format::Json => {
            let mut edits = Vec::new();
            json_edits(&serde_json::from_str(text)?, &mut edits);
            edits.into_iter().map(|v| v.to_string()).collect()
        }
        Format::Events => {
            let value: Value = serde_json::from_str(text)?;
            let mut edits = Vec::new();
            for key in ["params", "payload", "group"] {
                if let Some(child) = value.get(key) {
                    let mut candidates = Vec::new();
                    json_edits(child, &mut candidates);
                    for replacement in candidates {
                        let mut candidate = value.clone();
                        candidate[key] = replacement;
                        edits.push(candidate.to_string());
                    }
                }
            }
            edits
        }
        Format::Csv => {
            let row = serde_json::from_str::<Vec<String>>(text)?;
            (0..row.len())
                .filter(|&i| !row[i].is_empty())
                .map(|i| {
                    let mut candidate = row.clone();
                    candidate[i].clear();
                    serde_json::to_string(&candidate).unwrap()
                })
                .collect()
        }
        Format::Rust => rust_edits(text),
        _ => Vec::new(),
    })
}
