//! Boards (`.canvas`) and drawings (`.excalidraw`) in the index: backlinks, search, rename, and the way files are read.
use notora_lib::canvas::{is_canvas, pseudo_text, rewrite_file_refs};
use notora_lib::index::Index;
use notora_lib::links::{apply_move, LinkFormat};
use notora_lib::search::{search, Options};
use notora_lib::vault::Vault;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("notora-canvas-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn vault_with(name: &str, files: &[(&str, &str)]) -> (PathBuf, Vault) {
    let d = scratch(name);
    for (p, t) in files {
        put(&d, p, t);
    }
    let v = Vault::open(&d).unwrap();
    (d, v)
}

const BOARD: &str = "{\n\t\"nodes\": [\n\t\t{\"id\":\"a\",\"type\":\"text\",\"text\":\"Plan: see [[Idea]] and #roadmap\",\"x\":0,\"y\":0,\"width\":250,\"height\":60},\n\t\t{\"id\":\"b\",\"type\":\"file\",\"file\":\"Notes/Target.md\",\"x\":300,\"y\":0,\"width\":400,\"height\":400,\"color\":\"4\"},\n\t\t{\"id\":\"c\",\"type\":\"link\",\"url\":\"https://example.org/x\",\"x\":0,\"y\":200,\"width\":300,\"height\":100},\n\t\t{\"id\":\"d\",\"type\":\"group\",\"label\":\"Phase one\",\"x\":-20,\"y\":-20,\"width\":800,\"height\":500}\n\t],\n\t\"edges\": [\n\t\t{\"id\":\"e\",\"fromNode\":\"a\",\"toNode\":\"b\",\"label\":\"depends on\"}\n\t]\n}";

const DRAWING: &str = r#"{"type":"excalidraw","version":2,"elements":[
 {"id":"1","type":"rectangle","x":0,"y":0,"width":10,"height":10,"link":"[[Idea]]"},
 {"id":"2","type":"text","text":"Free text in a drawing","x":0,"y":0,"width":10,"height":10},
 {"id":"3","type":"embeddable","x":0,"y":0,"width":10,"height":10,"link":"notora-note:Notes/Target.md"},
 {"id":"4","type":"text","text":"gone [[Missing]]","isDeleted":true,"x":0,"y":0,"width":1,"height":1}
],"appState":{},"files":{}}"#;

fn vault() -> (PathBuf, Vault) {
    vault_with("v", &[("Idea.md", "# Idea"), ("Notes/Target.md", "body"), ("Plan.canvas", BOARD), ("Sketch.excalidraw", DRAWING), ("Other.md", "Plain note about Plan")])
}

#[test]
fn recognises_canvas_files() {
    assert!(is_canvas("a/Plan.canvas"));
    assert!(is_canvas("Sketch.EXCALIDRAW"));
    assert!(!is_canvas("Note.md"));
    // An Obsidian Excalidraw note is a normal Markdown note for the index.
    assert!(!is_canvas("Draw.excalidraw.md"));
}

#[test]
fn board_text_and_links_are_read() {
    let t = pseudo_text("Plan.canvas", BOARD).unwrap();
    assert!(t.contains("see [[Idea]]"));
    assert!(t.contains("![[Notes/Target.md]]"));
    assert!(t.contains("Phase one"));
    assert!(t.contains("depends on"));
    assert!(pseudo_text("Plan.canvas", "{ not json").is_none());
}

#[test]
fn drawing_text_and_links_are_read_and_deleted_elements_ignored() {
    let t = pseudo_text("Sketch.excalidraw", DRAWING).unwrap();
    assert!(t.contains("[[Idea]]"));
    assert!(t.contains("Free text in a drawing"));
    assert!(t.contains("![[Notes/Target.md]]"));
    assert!(!t.contains("Missing"));
}

#[test]
fn canvases_count_as_backlinks() {
    let (_d, v) = vault();
    let idx = Index::build(&v, Vec::new());
    let bl = idx.backlinks("Notes/Target.md");
    let sources: Vec<&str> = bl.linked.iter().map(|b| b.source.as_str()).collect();
    assert_eq!(sources, vec!["Plan.canvas", "Sketch.excalidraw"]);
    let bl = idx.backlinks("Idea.md");
    let sources: Vec<&str> = bl.linked.iter().map(|b| b.source.as_str()).collect();
    assert_eq!(sources, vec!["Plan.canvas", "Sketch.excalidraw"]);
    assert!(bl.linked[0].context.contains("see [[Idea]]"));
    // Boards are not notes: Dataview would not list them.
    assert!(!idx.notes.contains_key("Plan.canvas"));
    // and they are not orphans-making: the linked note has inlinks
    assert!(idx.inlinks_map().get("Idea.md").is_some_and(|v| v.contains(&"Plan.canvas".to_string())));
}

#[test]
fn board_text_is_searchable() {
    let (_d, v) = vault();
    let idx = Index::build(&v, Vec::new());
    let r = search(&idx, "depends on", &Options::default());
    assert_eq!(r.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["Plan.canvas"]);
    let r = search(&idx, "free text", &Options::default());
    assert_eq!(r.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["Sketch.excalidraw"]);
}

#[test]
fn index_follows_changes_of_a_board() {
    let (d, v) = vault();
    let mut idx = Index::build(&v, Vec::new());
    put(&d, "Plan.canvas", "{\"nodes\":[],\"edges\":[]}");
    idx.update_file(&v, "Plan.canvas");
    assert_eq!(idx.backlinks("Notes/Target.md").linked.iter().map(|b| b.source.as_str()).collect::<Vec<_>>(), vec!["Sketch.excalidraw"]);
    std::fs::remove_file(d.join("Sketch.excalidraw")).unwrap();
    idx.update_file(&v, "Sketch.excalidraw");
    assert!(idx.backlinks("Notes/Target.md").linked.is_empty());
}

#[test]
fn renaming_a_linked_file_rewrites_the_board_in_place() {
    let (d, v) = vault();
    let mut idx = Index::build(&v, Vec::new());
    let rep = apply_move(&v, &mut idx, "Notes/Target.md", "Notes/Renamed.md", LinkFormat::Shortest, true).unwrap();
    assert!(rep.files >= 1);
    let after = std::fs::read_to_string(d.join("Plan.canvas")).unwrap();
    // Only the path changed: same text everywhere else, same key order.
    assert_eq!(after, BOARD.replace("Notes/Target.md", "Notes/Renamed.md"));
    assert!(idx.backlinks("Notes/Renamed.md").linked.iter().any(|b| b.source == "Plan.canvas"));
}

#[test]
fn rewrite_keeps_unknown_fields_and_other_files() {
    let raw = "{\"nodes\":[{\"id\":\"x\",\"type\":\"file\",\"file\":\"a.md\",\"future\":{\"k\":[1]},\"x\":0,\"y\":0,\"width\":1,\"height\":1},{\"id\":\"y\",\"type\":\"file\",\"file\":\"b.md\",\"x\":0,\"y\":0,\"width\":1,\"height\":1}],\"edges\":[]}";
    let mut m: HashMap<&str, &str> = HashMap::new();
    m.insert("a.md", "dir/a2.md");
    let (out, n) = rewrite_file_refs("B.canvas", raw, &m).unwrap();
    assert_eq!(n, 1);
    assert_eq!(out, raw.replace("\"a.md\"", "\"dir/a2.md\""));
    assert!(rewrite_file_refs("B.canvas", raw, &HashMap::new()).is_none());
    // Drawings are not rewritten.
    assert!(rewrite_file_refs("S.excalidraw", raw, &m).is_none());
}
