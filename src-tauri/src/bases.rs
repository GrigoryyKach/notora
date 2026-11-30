//! Bases: `.base` files in Obsidian's YAML format. A base lists the notes of the vault that pass its filters as
//! a table or as cards, with formulas and sorting. Cell edits are written back to the notes' frontmatter by
//! the UI, through the same code as the properties editor.
//!
//! Supported: `filters` (strings, `and`, `or`, `not`), `formulas`, `properties` (`displayName`), and per view
//! `type` (`table`, `cards`), `name`, `filters`, `order`, `sort` (`property`, `direction`) and `limit`.

use crate::dql::{cmp_v, parse_expr, Ctx, Row, E, V};
use crate::index::Index;
use serde::Serialize;
use serde_json::{json, Value as J};
use std::cmp::Ordering;

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ViewMeta {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub id: String,
    pub name: String,
    /// A frontmatter property, which a cell edit can change.
    pub editable: bool,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BaseRow {
    pub path: String,
    pub cells: Vec<J>,
    /// The frontmatter value of each editable column (null elsewhere): the editor needs its type.
    pub raw: Vec<J>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BaseOut {
    pub views: Vec<ViewMeta>,
    pub view: usize,
    pub columns: Vec<Column>,
    pub rows: Vec<BaseRow>,
    pub total: usize,
    pub ms: u64,
    pub error: Option<String>,
}

enum Flt {
    And(Vec<Flt>),
    Or(Vec<Flt>),
    Not(Vec<Flt>),
    Expr(E),
}

fn parse_filter(j: &J) -> Result<Flt, String> {
    match j {
        J::String(s) => parse_expr(s).map(Flt::Expr).map_err(|e| format!("filter \"{s}\": {} (column {})", e.message, e.col)),
        J::Object(o) => {
            let (k, v) = o.iter().next().ok_or("an empty filter")?;
            let list = |v: &J| -> Result<Vec<Flt>, String> {
                match v {
                    J::Array(a) => a.iter().map(parse_filter).collect(),
                    other => Ok(vec![parse_filter(other)?]),
                }
            };
            match k.as_str() {
                "and" => Ok(Flt::And(list(v)?)),
                "or" => Ok(Flt::Or(list(v)?)),
                "not" => Ok(Flt::Not(list(v)?)),
                other => Err(format!("unknown filter operator \"{other}\" (use and, or or not)")),
            }
        }
        J::Null => Ok(Flt::And(vec![])),
        _ => Err("a filter is a string, or an object with and, or or not".into()),
    }
}

fn pass(ctx: &Ctx, row: &Row, f: &Flt) -> bool {
    match f {
        Flt::And(l) => l.iter().all(|x| pass(ctx, row, x)),
        Flt::Or(l) => l.is_empty() || l.iter().any(|x| pass(ctx, row, x)),
        Flt::Not(l) => !l.iter().any(|x| pass(ctx, row, x)),
        Flt::Expr(e) => ctx.eval(e, row).truthy(),
    }
}

fn pretty(id: &str) -> String {
    let base = id.rsplit('.').next().unwrap_or(id);
    let mut c = base.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn cell_value(ctx: &Ctx, row: &Row, id: &str) -> V {
    let path = row.path.clone().unwrap_or_default();
    if let Some(rest) = id.strip_prefix("formula.") {
        return ctx.eval(&E::Field(Box::new(E::Var("formula".into())), rest.to_string()), row);
    }
    if let Some(rest) = id.strip_prefix("file.") {
        return ctx.eval(&E::Field(Box::new(E::Var("file".into())), rest.to_string()), row);
    }
    let key = id.strip_prefix("note.").unwrap_or(id);
    ctx.page_field(&path, key)
}

pub fn run_base(idx: &Index, base_path: &str, text: &str, view_index: usize) -> BaseOut {
    let t0 = std::time::Instant::now();
    let mut out = BaseOut::default();
    let doc: J = match serde_yaml::from_str::<J>(text) {
        Ok(J::Null) => J::Object(Default::default()),
        Ok(v) => v,
        Err(e) => {
            out.error = Some(format!("This base is not valid YAML: {e}"));
            return out;
        }
    };
    let Some(root) = doc.as_object() else {
        out.error = Some("A base file must be a YAML mapping (filters, formulas, views).".into());
        return out;
    };
    let views: Vec<J> = match root.get("views") {
        Some(J::Array(a)) if !a.is_empty() => a.clone(),
        Some(J::Array(_)) | None => vec![json!({ "type": "table", "name": "Table" })],
        Some(_) => {
            out.error = Some("\"views\" must be a list.".into());
            return out;
        }
    };
    out.views = views
        .iter()
        .enumerate()
        .map(|(i, v)| ViewMeta {
            name: v.get("name").and_then(|n| n.as_str()).map(str::to_string).unwrap_or_else(|| format!("View {}", i + 1)),
            kind: v.get("type").and_then(|n| n.as_str()).unwrap_or("table").to_string(),
        })
        .collect();
    for v in &out.views {
        if v.kind != "table" && v.kind != "cards" {
            out.error = Some(format!("The view \"{}\" has the type \"{}\"; Notora shows table and cards views.", v.name, v.kind));
            return out;
        }
    }
    let vi = view_index.min(views.len() - 1);
    out.view = vi;
    let view = &views[vi];

    let mut ctx = Ctx::new(idx, base_path);
    if let Some(J::Object(f)) = root.get("formulas") {
        for (name, e) in f {
            let Some(src) = e.as_str() else { continue };
            match parse_expr(src) {
                Ok(parsed) => {
                    ctx.formulas.insert(name.clone(), parsed);
                }
                Err(err) => {
                    out.error = Some(format!("The formula \"{name}\" is not valid: {} (column {})", err.message, err.col));
                    return out;
                }
            }
        }
    }
    let base_filter = match root.get("filters").map(parse_filter).transpose() {
        Ok(f) => f,
        Err(e) => {
            out.error = Some(e);
            return out;
        }
    };
    let view_filter = match view.get("filters").map(parse_filter).transpose() {
        Ok(f) => f,
        Err(e) => {
            out.error = Some(e);
            return out;
        }
    };

    let order: Vec<String> = match view.get("order") {
        Some(J::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        _ => vec!["file.name".into()],
    };
    let props = root.get("properties").and_then(|p| p.as_object());
    out.columns = order
        .iter()
        .map(|id| Column {
            id: id.clone(),
            name: props.and_then(|p| p.get(id)).and_then(|p| p.get("displayName")).and_then(|n| n.as_str()).map(str::to_string).unwrap_or_else(|| pretty(id)),
            editable: !id.starts_with("file.") && !id.starts_with("formula."),
        })
        .collect();

    let paths = idx.sorted_paths();
    let mut rows: Vec<Row> = Vec::new();
    for p in paths.iter() {
        let row = Row { path: Some(p.clone()), task: None, vars: Vec::new() };
        if base_filter.as_ref().is_none_or(|f| pass(&ctx, &row, f)) && view_filter.as_ref().is_none_or(|f| pass(&ctx, &row, f)) {
            rows.push(row);
        }
    }
    if let Some(J::Array(sorts)) = view.get("sort") {
        let keys: Vec<(String, bool)> = sorts
            .iter()
            .filter_map(|s| Some((s.get("property")?.as_str()?.to_string(), s.get("direction").and_then(|d| d.as_str()).is_some_and(|d| d.eq_ignore_ascii_case("desc")))))
            .collect();
        let mut keyed: Vec<(Vec<V>, Row)> = rows.drain(..).map(|r| (keys.iter().map(|(k, _)| cell_value(&ctx, &r, k)).collect(), r)).collect();
        keyed.sort_by(|a, b| {
            for (i, (_, desc)) in keys.iter().enumerate() {
                let o = cmp_v(&a.0[i], &b.0[i]);
                let o = if *desc { o.reverse() } else { o };
                if o != Ordering::Equal {
                    return o;
                }
            }
            Ordering::Equal
        });
        rows = keyed.into_iter().map(|x| x.1).collect();
    }
    out.total = rows.len();
    if let Some(n) = view.get("limit").and_then(|l| l.as_u64()) {
        rows.truncate(n as usize);
    }
    for r in &rows {
        let path = r.path.clone().unwrap_or_default();
        let fm = idx.notes.get(&path).and_then(|n| n.parsed.frontmatter.as_ref());
        let mut cells = Vec::with_capacity(order.len());
        let mut raw = Vec::with_capacity(order.len());
        for (i, id) in order.iter().enumerate() {
            let v = cell_value(&ctx, r, id);
            // `file.name` links to the note.
            cells.push(if id == "file.name" { ctx.to_json(&V::Link(path.clone(), None)) } else { ctx.to_json(&v) });
            raw.push(if out.columns[i].editable { fm.and_then(|f| f.get(id.strip_prefix("note.").unwrap_or(id))).cloned().unwrap_or(J::Null) } else { J::Null });
        }
        out.rows.push(BaseRow { path, cells, raw });
    }
    out.ms = t0.elapsed().as_millis() as u64;
    out
}
