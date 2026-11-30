//! Logic without a window: path confinement, atomic writes, trash modes, the index, link resolution, rename with
//! link updates, search operators, templates and daily notes, and the file watcher.
use chrono::NaiveDate;
use notora_lib::index::Index;
use notora_lib::links::{apply_move, plan_move, LinkFormat};
use notora_lib::parse::{self, split_frontmatter};
use notora_lib::search::{search, Options};
use notora_lib::session::Session;
use notora_lib::template::{daily_path, format_moment, insert_into, render, Vars};
use notora_lib::vault::{validate_name, TrashMode, Vault};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::Duration;

fn scratch(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("notora-test-{name}-{}-{n}", std::process::id()));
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

fn index_of(v: &Vault) -> Index {
    Index::build(v, Vec::new())
}

// ───────────── confinement ─────────────

#[test]
fn rejects_escapes_and_absolute_paths() {
    let (_d, v) = vault_with("escape", &[("a.md", "x")]);
    for bad in ["../x.md", "a/../../x.md", "/etc/passwd", "C:/Windows/win.ini", "a\\b.md", "..", "x/../../y", "C:x"] {
        assert!(v.resolve(bad).is_err(), "{bad} must be rejected");
    }
    assert!(v.resolve("a.md").is_ok());
    assert!(v.resolve("new/deep/file.md").is_ok());
    assert!(v.resolve("./a.md").is_ok());
    assert!(v.read_text("../outside.md").is_err());
    assert!(v.write_text("../outside.md", "x").is_err());
}

#[test]
fn obsidian_and_notora_folders_are_not_user_files() {
    let (d, v) = vault_with("protected", &[(".obsidian/app.json", "{}"), ("a.md", "x")]);
    assert_eq!(v.resolve(".obsidian/app.json").unwrap_err(), "protected");
    assert!(v.write_text(".obsidian/app.json", "{}").is_err());
    assert!(v.delete(".obsidian", TrashMode::Permanent, "").is_err());
    assert!(v.move_path(".obsidian", "x", ).is_err());
    assert_eq!(std::fs::read_to_string(d.join(".obsidian/app.json")).unwrap(), "{}");
    // Dot-folders are not listed.
    let list: Vec<String> = v.list().into_iter().map(|e| e.path).collect();
    assert_eq!(list, vec!["a.md".to_string()]);
}

#[cfg(windows)]
fn link_dir(link: &Path, target: &Path) -> bool {
    // A junction needs no privilege.
    std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().map(|o| o.status.success()).unwrap_or(false)
}
#[cfg(unix)]
fn link_dir(link: &Path, target: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[test]
fn a_link_that_leaves_the_vault_is_refused() {
    let outside = scratch("outside");
    put(&outside, "secret.md", "secret");
    let (d, v) = vault_with("symlink", &[("a.md", "x")]);
    if !link_dir(&d.join("escape"), &outside) {
        eprintln!("cannot create a directory link here, skipping");
        return;
    }
    assert!(v.resolve("escape/secret.md").is_err());
    assert!(v.read_text("escape/secret.md").is_err());
    assert!(v.write_text("escape/new.md", "x").is_err());
    assert!(v.delete("escape/secret.md", TrashMode::Permanent, "").is_err());
    assert!(outside.join("secret.md").exists());
    // The listing and the index do not follow it either.
    let list: Vec<String> = v.list().into_iter().map(|e| e.path).collect();
    assert!(!list.iter().any(|p| p.contains("secret")), "{list:?}");
    let idx = index_of(&v);
    assert!(idx.notes.keys().all(|p| !p.contains("secret")));
    // A link that stays inside is fine.
    put(&d, "real/inner.md", "i");
    assert!(link_dir(&d.join("alias"), &d.join("real")));
    assert!(v.read_text("alias/inner.md").is_ok());
}

#[test]
fn atomic_write_replaces_and_leaves_no_temp_file() {
    let (d, v) = vault_with("atomic", &[]);
    v.write_text("n/a.md", "one").unwrap();
    v.write_text("n/a.md", "two").unwrap();
    assert_eq!(v.read_text("n/a.md").unwrap().0, "two");
    let names: Vec<String> = std::fs::read_dir(d.join("n")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["a.md".to_string()]);
}

#[test]
fn bom_is_dropped_on_read() {
    let (d, v) = vault_with("bom", &[]);
    std::fs::write(d.join("a.md"), b"\xEF\xBB\xBF# T").unwrap();
    assert_eq!(v.read_text("a.md").unwrap().0, "# T");
}

#[test]
fn name_validation() {
    assert!(validate_name("Note.md").is_ok());
    assert!(validate_name("Заметка 1.md").is_ok());
    for bad in ["", "  ", "a/b", "a\\b", "a:b", "a?b", "a*b", "a\"b", "a<b", "a|b", "con", "NUL.md", "x.", "x ", "..", "a\tb"] {
        assert!(validate_name(bad).is_err(), "{bad:?}");
    }
    let (_d, v) = vault_with("names", &[]);
    assert!(v.create_file("bad?.md", "").is_err());
    assert!(v.create_file("ok.md", "").is_ok());
    assert_eq!(v.create_file("ok.md", "").unwrap_err(), "exists");
}

#[test]
fn move_copy_and_conflicts() {
    let (_d, v) = vault_with("fsops", &[("a.md", "A"), ("dir/b.md", "B"), ("c.md", "C")]);
    assert_eq!(v.move_path("a.md", "c.md").unwrap_err(), "exists");
    v.move_path("a.md", "x/y/a2.md").unwrap();
    assert!(v.exists("x/y/a2.md") && !v.exists("a.md"));
    assert_eq!(v.move_path("dir", "dir/sub").unwrap_err(), "into_self");
    assert_eq!(v.copy_path("c.md").unwrap(), "c copy.md");
    assert_eq!(v.copy_path("c.md").unwrap(), "c copy 2.md");
    assert_eq!(v.copy_path("dir").unwrap(), "dir copy");
    assert_eq!(v.read_text("dir copy/b.md").unwrap().0, "B");
    // A change of letter case is not a conflict with itself.
    v.move_path("c.md", "C.md").unwrap();
}

// ───────────── trash ─────────────

#[test]
fn trash_into_a_vault_folder_keeps_the_structure() {
    let (d, v) = vault_with("trash-folder", &[("a/b.md", "B"), ("c.md", "C")]);
    v.delete("a/b.md", TrashMode::Folder, ".trash").unwrap();
    assert!(!v.exists("a/b.md"));
    assert!(d.join(".trash/a/b.md").exists());
    put(&d, "a/b.md", "B2");
    v.delete("a/b.md", TrashMode::Folder, ".trash").unwrap();
    assert!(d.join(".trash/a/b 2.md").exists());
    // A custom folder inside the vault works; one that leaves it does not.
    v.delete("c.md", TrashMode::Folder, "Bin/old").unwrap();
    assert!(d.join("Bin/old/c.md").exists());
    put(&d, "z.md", "z");
    assert!(v.delete("z.md", TrashMode::Folder, "../elsewhere").is_err());
    assert!(v.exists("z.md"));
}

#[test]
fn permanent_delete_and_the_vault_root_is_safe() {
    let (d, v) = vault_with("trash-perm", &[("a/b.md", "B")]);
    assert!(v.delete("", TrashMode::Permanent, "").is_err());
    assert!(v.delete(".", TrashMode::Permanent, "").is_err());
    v.delete("a", TrashMode::Permanent, "").unwrap();
    assert!(!d.join("a").exists());
    assert!(d.exists());
}

#[cfg(windows)]
#[test]
fn system_trash_removes_the_file() {
    let (d, v) = vault_with("trash-sys", &[("gone.md", "bye")]);
    v.delete("gone.md", TrashMode::System, "").unwrap();
    assert!(!d.join("gone.md").exists());
}

// ───────────── parsing and the index ─────────────

#[test]
fn parses_links_headings_tags_tasks_and_frontmatter() {
    let text = "---\ntags: [alpha, \"beta/gamma\"]\naliases:\n  - Other name\nrating: 3\ndone: true\n---\n# Title\n\nSee [[Note A]], [[Folder/Note B#Part|shown]], ![[pic.png|300]] and [[Note C#^blk]].\nA #tag and #nested/tag but not a heading.\nInline `[[not a link]]` and `#nottag`.\n\n```\n[[in fence]] #fence\n```\n\n- [ ] open task\n- [x] done task\n\nA block ^abc123\n[md](other.md#h) and [web](https://x.y/#frag)\n";
    let p = parse::parse(text);
    let t: Vec<(&str, Option<&str>, Option<&str>, bool)> = p.links.iter().map(|l| (l.target.as_str(), l.anchor.as_deref(), l.alias.as_deref(), l.embed)).collect();
    assert_eq!(
        t,
        vec![
            ("Note A", None, None, false),
            ("Folder/Note B", Some("Part"), Some("shown"), false),
            ("pic.png", None, Some("300"), true),
            ("Note C", Some("^blk"), None, false),
            ("other.md", Some("h"), None, false),
        ]
    );
    assert_eq!(p.headings.len(), 1);
    assert_eq!(p.headings[0].text, "Title");
    assert_eq!(p.headings[0].line, 7);
    assert_eq!(p.tags, vec!["alpha", "beta/gamma", "nested/tag", "tag"]);
    assert_eq!(p.aliases, vec!["Other name"]);
    assert_eq!(p.tasks.len(), 2);
    assert!(!p.tasks[0].done && p.tasks[1].done);
    assert_eq!(p.blocks, vec!["abc123"]);
    let fm = p.frontmatter.unwrap();
    assert_eq!(fm["rating"], 3);
    assert_eq!(fm["done"], true);
}

#[test]
fn frontmatter_split_edge_cases() {
    assert!(split_frontmatter("no front").is_none());
    assert!(split_frontmatter("---\nunterminated\n").is_none());
    let (y, body, lines) = split_frontmatter("---\na: 1\n---\nBody").unwrap();
    assert_eq!(y, "a: 1\n");
    assert_eq!(&"---\na: 1\n---\nBody"[body..], "Body");
    assert_eq!(lines, 3);
    assert!(split_frontmatter("---\r\na: 1\r\n---\r\nB").is_some());
}

#[test]
fn numeric_hash_is_not_a_tag() {
    let p = parse::parse("Issue #123 and #v2 and (#paren)");
    assert_eq!(p.tags, vec!["paren", "v2"]);
}

#[test]
fn link_resolution_follows_obsidian_rules() {
    let (_d, v) = vault_with(
        "resolve",
        &[
            ("Home.md", ""),
            ("People/Anna.md", ""),
            ("Work/Plans/Roadmap.md", ""),
            ("Work/Roadmap.md", ""),
            ("Archive/Roadmap.md", ""),
            ("img/pic.PNG", "x"),
            ("Work/Notes/Todo.md", ""),
        ],
    );
    let idx = index_of(&v);
    let r = |t: &str, from: &str| idx.resolve(t, from);
    // Shortest path: the name alone, any folder, case-insensitive.
    assert_eq!(r("anna", "Home.md").path.as_deref(), Some("People/Anna.md"));
    assert_eq!(r("Anna.md", "Home.md").path.as_deref(), Some("People/Anna.md"));
    assert_eq!(r("pic.png", "Home.md").path.as_deref(), Some("img/pic.PNG"));
    // A path matches the end of a full path, and the full path always works.
    assert_eq!(r("Notes/Todo", "Home.md").path.as_deref(), Some("Work/Notes/Todo.md"));
    assert_eq!(r("Work/Notes/Todo", "Home.md").path.as_deref(), Some("Work/Notes/Todo.md"));
    // Ambiguous: the note in the same folder wins, then the fewest folders; the answer says it was ambiguous.
    let a = r("Roadmap", "Work/Plans/Other.md");
    assert_eq!(a.path.as_deref(), Some("Work/Plans/Roadmap.md"));
    assert!(a.ambiguous);
    assert_eq!(r("Roadmap", "Work/Other.md").path.as_deref(), Some("Work/Roadmap.md"));
    assert_eq!(r("Roadmap", "Home.md").path.as_deref(), Some("Archive/Roadmap.md"));
    // Unresolved and self links.
    assert_eq!(r("Nope", "Home.md").path, None);
    assert_eq!(r("", "Home.md").path.as_deref(), Some("Home.md"));
    // Relative forms.
    assert_eq!(r("../People/Anna", "Work/Roadmap.md").path.as_deref(), Some("People/Anna.md"));
    assert_eq!(r("./Plans/Roadmap", "Work/X.md").path.as_deref(), Some("Work/Plans/Roadmap.md"));
    assert_eq!(r("../../../x", "Work/Roadmap.md").path, None);
}

#[test]
fn backlinks_linked_and_unlinked() {
    let (_d, v) = vault_with(
        "backlinks",
        &[
            ("Target.md", "---\naliases: [The Target]\n---\nbody"),
            ("A.md", "One link [[Target]] here"),
            ("B.md", "Embeds ![[target]] too"),
            ("C.md", "Mentions Target in plain text, and the target again"),
            ("D.md", "Says The Target only; also [[Target|x]]"),
            ("E.md", "Nothing here. Targeted? no"),
        ],
    );
    let idx = index_of(&v);
    let bl = idx.backlinks("Target.md");
    let linked: Vec<&str> = bl.linked.iter().map(|b| b.source.as_str()).collect();
    assert_eq!(linked, vec!["A.md", "B.md", "D.md"]);
    let unlinked: Vec<&str> = bl.unlinked.iter().map(|b| b.source.as_str()).collect();
    assert_eq!(unlinked, vec!["C.md"]);
}

#[test]
fn tags_aliases_and_property_types() {
    let (_d, v) = vault_with(
        "meta",
        &[("a.md", "---\ntags: [x, y]\nn: 4\nok: true\nwhen: 2026-01-02\nitems: [1, 2]\n---\n#x text"), ("b.md", "---\ntags: x\n---\n")],
    );
    let idx = index_of(&v);
    let tags = idx.tags();
    assert_eq!(tags.iter().find(|t| t.tag == "x").unwrap().count, 2);
    assert_eq!(tags.iter().find(|t| t.tag == "y").unwrap().count, 1);
    let kinds: std::collections::HashMap<String, String> = idx.properties().into_iter().map(|p| (p.name, p.kind)).collect();
    assert_eq!(kinds["n"], "number");
    assert_eq!(kinds["ok"], "checkbox");
    assert_eq!(kinds["when"], "date");
    assert_eq!(kinds["items"], "list");
}

#[test]
fn excluded_folders_are_not_indexed_but_stay_in_the_tree() {
    let (_d, v) = vault_with("excluded", &[("keep/a.md", "x"), ("skip/b.md", "x")]);
    let idx = Index::build(&v, vec!["skip".into()]);
    assert!(idx.notes.contains_key("keep/a.md") && !idx.notes.contains_key("skip/b.md"));
    assert!(idx.files.contains_key("skip/b.md"));
}

#[test]
fn index_follows_file_changes() {
    let (d, v) = vault_with("update", &[("a.md", "[[b]]")]);
    let mut idx = index_of(&v);
    assert!(idx.resolve("b", "a.md").path.is_none());
    put(&d, "b.md", "new");
    idx.update_file(&v, "b.md");
    assert_eq!(idx.resolve("b", "a.md").path.as_deref(), Some("b.md"));
    std::fs::remove_file(d.join("b.md")).unwrap();
    idx.update_file(&v, "b.md");
    assert!(idx.resolve("b", "a.md").path.is_none());
    put(&d, "dir/c.md", "c");
    idx.update_file(&v, "dir/c.md");
    std::fs::remove_dir_all(d.join("dir")).unwrap();
    idx.remove_prefix("dir");
    assert!(!idx.notes.contains_key("dir/c.md"));
}

// ───────────── rename with link updates ─────────────


#[test]
fn rename_rewrites_links_and_keeps_aliases_headings_and_embeds() {
    let (d, v) = vault_with(
        "rename",
        &[
            ("Old.md", "# Old\n## Part\n^b1"),
            ("pic.png", "x"),
            ("a.md", "[[Old]] [[old|shown]] [[Old#Part]] [[Old#^b1|blk]] ![[Old]] [[Old.md]] `[[Old]]`\n```\n[[Old]]\n```"),
            ("sub/b.md", "[[Old#Part|text]] and [[Other]] and [t](../Old.md#Part)"),
        ],
    );
    let mut idx = index_of(&v);
    let plan = plan_move(&idx, "Old.md", "New name.md", LinkFormat::Shortest);
    assert_eq!(plan.report.files, 2);
    assert_eq!(plan.report.links, 8);
    let rep = apply_move(&v, &mut idx, "Old.md", "New name.md", LinkFormat::Shortest, true).unwrap();
    assert_eq!(rep.links, 8);
    assert!(!v.exists("Old.md") && v.exists("New name.md"));
    assert_eq!(
        std::fs::read_to_string(d.join("a.md")).unwrap(),
        "[[New name]] [[New name|shown]] [[New name#Part]] [[New name#^b1|blk]] ![[New name]] [[New name.md]] `[[Old]]`\n```\n[[Old]]\n```"
    );
    assert_eq!(std::fs::read_to_string(d.join("sub/b.md")).unwrap(), "[[New name#Part|text]] and [[Other]] and [t](../New%20name.md#Part)");
    // The index is current right away.
    assert_eq!(idx.resolve("New name", "a.md").path.as_deref(), Some("New name.md"));
}

#[test]
fn moving_a_note_to_another_folder_keeps_short_links_and_updates_path_links() {
    let (d, v) = vault_with("move", &[("x.md", "body"), ("a.md", "[[x]] and [[x#H]]"), ("b.md", "[[x]]")]);
    let mut idx = index_of(&v);
    apply_move(&v, &mut idx, "x.md", "Deep/er/x.md", LinkFormat::Shortest, true).unwrap();
    assert_eq!(std::fs::read_to_string(d.join("a.md")).unwrap(), "[[x]] and [[x#H]]");
    // Links written with a path are updated.
    let (d2, v2) = vault_with("move2", &[("x.md", "body"), ("a.md", "[[x.md]] and [[sub/y]]"), ("sub/y.md", "")]);
    let mut idx2 = index_of(&v2);
    apply_move(&v2, &mut idx2, "sub/y.md", "other/y.md", LinkFormat::Shortest, true).unwrap();
    assert_eq!(std::fs::read_to_string(d2.join("a.md")).unwrap(), "[[x.md]] and [[other/y]]");
}

#[test]
fn renaming_to_an_ambiguous_name_uses_the_path() {
    let (d, v) = vault_with("ambig", &[("Plan.md", ""), ("sub/Other.md", ""), ("a.md", "[[Other]] [[Other#H|x]]")]);
    let mut idx = index_of(&v);
    // The new name already exists at the root, so a bare name would now point at the wrong note.
    apply_move(&v, &mut idx, "sub/Other.md", "sub/Plan.md", LinkFormat::Shortest, true).unwrap();
    assert_eq!(std::fs::read_to_string(d.join("a.md")).unwrap(), "[[sub/Plan]] [[sub/Plan#H|x]]");
}

#[test]
fn folder_rename_updates_links_to_everything_inside() {
    let (d, v) = vault_with("folder", &[("Projects/P1.md", ""), ("Projects/img/i.png", "x"), ("a.md", "[[Projects/P1]] [[P1]] ![[Projects/img/i.png]]")]);
    let mut idx = index_of(&v);
    let rep = apply_move(&v, &mut idx, "Projects", "Work", LinkFormat::Shortest, true).unwrap();
    assert_eq!(rep.links, 2);
    assert_eq!(std::fs::read_to_string(d.join("a.md")).unwrap(), "[[Work/P1]] [[P1]] ![[Work/img/i.png]]");
    assert!(idx.notes.contains_key("Work/P1.md") && !idx.notes.contains_key("Projects/P1.md"));
}

#[test]
fn link_format_absolute_and_relative() {
    let (d, v) = vault_with("fmt", &[("x.md", ""), ("n/a.md", "[[x]]")]);
    let mut idx = index_of(&v);
    apply_move(&v, &mut idx, "x.md", "z/x2.md", LinkFormat::Absolute, true).unwrap();
    assert_eq!(std::fs::read_to_string(d.join("n/a.md")).unwrap(), "[[z/x2]]");
    apply_move(&v, &mut idx, "z/x2.md", "z/x3.md", LinkFormat::Relative, true).unwrap();
    assert_eq!(std::fs::read_to_string(d.join("n/a.md")).unwrap(), "[[../z/x3]]");
}

#[test]
fn moving_without_updating_links_changes_no_other_note() {
    let (d, v) = vault_with("noupdate", &[("x.md", ""), ("a.md", "[[x]]")]);
    let mut idx = index_of(&v);
    apply_move(&v, &mut idx, "x.md", "y.md", LinkFormat::Shortest, false).unwrap();
    assert_eq!(std::fs::read_to_string(d.join("a.md")).unwrap(), "[[x]]");
}

// ───────────── search ─────────────

fn s(idx: &Index, q: &str, case: bool) -> Vec<String> {
    let r = search(idx, q, &Options { match_case: case, limit: 0 });
    r.files.into_iter().map(|f| f.path).collect()
}

fn search_vault() -> (PathBuf, Index) {
    let (d, v) = vault_with(
        "search",
        &[
            ("Recipes/Bread.md", "---\ntags: [food]\n---\nFlour water salt.\nMix flour and water, then wait."),
            ("Recipes/Soup.md", "Water, salt and carrot #food/soup\nboil the water"),
            ("Notes/Meeting.md", "Discuss flour prices\nwater cooler talk"),
            ("Journal.md", "Plain day. No cooking at all."),
            ("Notes/Flour log.md", "stock: 5 bags"),
        ],
    );
    (d, index_of(&v))
}

#[test]
fn search_terms_phrases_and_exclusion() {
    let (_d, idx) = search_vault();
    assert_eq!(s(&idx, "flour water", false), vec!["Notes/Meeting.md", "Recipes/Bread.md"]);
    assert_eq!(s(&idx, "\"flour and water\"", false), vec!["Recipes/Bread.md"]);
    assert_eq!(s(&idx, "water -flour", false), vec!["Recipes/Soup.md"]);
    assert_eq!(s(&idx, "water -\"then wait\"", false), vec!["Notes/Meeting.md", "Recipes/Soup.md"]);
    // The file name counts and sorts first.
    assert_eq!(s(&idx, "flour", false)[0], "Notes/Flour log.md");
}

#[test]
fn search_match_case_and_regex() {
    let (_d, idx) = search_vault();
    assert!(s(&idx, "FLOUR", false).contains(&"Recipes/Bread.md".to_string()));
    assert!(s(&idx, "FLOUR", true).is_empty());
    assert_eq!(s(&idx, "Flour", true).len(), 2);
    assert_eq!(s(&idx, "/wat\\w+ salt/", false), vec!["Recipes/Bread.md"]);
    assert_eq!(s(&idx, "/^boil/", false), vec!["Recipes/Soup.md"]);
    let r = search(&idx, "/(unclosed/", &Options::default());
    assert!(r.error.is_some() && r.files.is_empty());
}

#[test]
fn search_path_file_tag_and_line_operators() {
    let (_d, idx) = search_vault();
    assert_eq!(s(&idx, "path:Notes", false), vec!["Notes/Flour log.md", "Notes/Meeting.md"]);
    assert_eq!(s(&idx, "path:notes water", false), vec!["Notes/Meeting.md"]);
    assert_eq!(s(&idx, "file:soup", false), vec!["Recipes/Soup.md"]);
    assert_eq!(s(&idx, "tag:food", false), vec!["Recipes/Bread.md", "Recipes/Soup.md"]);
    assert_eq!(s(&idx, "tag:#food/soup", false), vec!["Recipes/Soup.md"]);
    assert_eq!(s(&idx, "tag:food -path:Recipes/Soup", false), vec!["Recipes/Bread.md"]);
    // `line:` needs the words on one line.
    assert_eq!(s(&idx, "line:(flour water)", false), vec!["Recipes/Bread.md"]);
    assert_eq!(s(&idx, "line:(flour prices)", false), vec!["Notes/Meeting.md"]);
}

#[test]
fn search_hits_have_line_numbers_and_highlight_ranges() {
    let (_d, idx) = search_vault();
    let r = search(&idx, "water", &Options::default());
    let bread = r.files.iter().find(|f| f.path == "Recipes/Bread.md").unwrap();
    assert_eq!(bread.count, 2);
    assert_eq!(bread.hits[0].line, 3);
    let h = &bread.hits[0];
    let hl: String = h.text.chars().skip(h.ranges[0].0).take(h.ranges[0].1 - h.ranges[0].0).collect();
    assert_eq!(hl.to_lowercase(), "water");
    assert!(r.total_matches >= 5);
}

#[test]
fn search_long_lines_are_cut_around_the_match() {
    let long = format!("{} needle {}", "x ".repeat(200), "y ".repeat(200));
    let (_d, v) = vault_with("longline", &[("a.md", &long)]);
    let idx = index_of(&v);
    let r = search(&idx, "needle", &Options::default());
    let h = &r.files[0].hits[0];
    assert!(h.text.starts_with('…') && h.text.chars().count() <= 205);
    let hl: String = h.text.chars().skip(h.ranges[0].0).take(h.ranges[0].1 - h.ranges[0].0).collect();
    assert_eq!(hl, "needle");
}

// ───────────── templates and dates ─────────────

fn dt() -> chrono::NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 11, 30).unwrap().and_hms_opt(14, 5, 9).unwrap()
}

#[test]
fn moment_formats() {
    let t = dt();
    assert_eq!(format_moment("YYYY-MM-DD", &t, "en"), "2026-11-30");
    assert_eq!(format_moment("dddd, D MMMM YYYY", &t, "en"), "Monday, 30 November 2026");
    assert_eq!(format_moment("ddd MMM Do YY", &t, "en"), "Mon Nov 30th 26");
    assert_eq!(format_moment("HH:mm:ss", &t, "en"), "14:05:09");
    assert_eq!(format_moment("h:mm A", &t, "en"), "2:05 PM");
    assert_eq!(format_moment("[Week] W, Q[Q] [YYYY]", &t, "en"), "Week 49, 4Q YYYY");
    assert_eq!(format_moment("YYYY/MM/YYYY-MM-DD", &t, "en"), "2026/11/2026-11-30");
    assert_eq!(format_moment("dddd", &t, "ru"), "понедельник");
    assert_eq!(format_moment("MMMM", &t, "uk"), "листопад");
    let jan1 = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
    assert_eq!(format_moment("h A DDD DDDD", &jan1, "en"), "12 AM 1 001");
    assert_eq!(format_moment("Do", &NaiveDate::from_ymd_opt(2026, 3, 2).unwrap().and_hms_opt(0, 0, 0).unwrap(), "en"), "2nd");
    assert_eq!(format_moment("Do", &NaiveDate::from_ymd_opt(2026, 3, 11).unwrap().and_hms_opt(0, 0, 0).unwrap(), "en"), "11th");
}

fn vars<'a>(title: &'a str) -> Vars<'a> {
    Vars { title, now: dt(), date_format: "YYYY-MM-DD", time_format: "HH:mm", lang: "en" }
}

#[test]
fn template_variables() {
    let out = render("# {{title}}\n{{date}} {{time}} | {{date:dddd}} | {{time:h:mm a}} | {{ title }} {{unknown}}", &vars("My note"));
    assert_eq!(out, "# My note\n2026-11-30 14:05 | Monday | 2:05 pm | My note {{unknown}}");
}

#[test]
fn template_frontmatter_merges_into_the_note() {
    let tpl = "---\ntags: [daily, new]\nmood:\ncreated: {{date}}\n---\n# {{title}}\nbody\n";
    let note = "---\ntags: [daily, mine]\ncreated: old\n---\nExisting";
    let r = insert_into(tpl, note, &vars("T"));
    assert_eq!(r.body, "# T\nbody\n");
    let fm = r.frontmatter.unwrap();
    let (yaml, _, _) = split_frontmatter(&fm).unwrap();
    let v: serde_json::Value = serde_yaml::from_str(yaml).unwrap();
    assert_eq!(v["tags"], serde_json::json!(["daily", "mine", "new"]));
    assert_eq!(v["created"], "old");
    assert!(v.get("mood").is_some());
    // A template without properties leaves the note's frontmatter alone.
    let r2 = insert_into("plain {{title}}", note, &vars("T"));
    assert!(r2.frontmatter.is_none());
    assert_eq!(r2.body, "plain T");
    // Into a note without properties the template's become its properties.
    let r3 = insert_into("---\na: 1\n---\nx", "no props", &vars("T"));
    assert!(r3.frontmatter.unwrap().starts_with("---\na: 1\n---\n"));
}

#[test]
fn daily_note_names() {
    let t = dt();
    assert_eq!(daily_path("", "", &t, "en"), "2026-11-30.md");
    assert_eq!(daily_path("Daily", "YYYY-MM-DD", &t, "en"), "Daily/2026-11-30.md");
    assert_eq!(daily_path("/Journal/", "YYYY/MM/DD dddd", &t, "en"), "Journal/2026/11/30 Monday.md");
    assert_eq!(daily_path("Дневник", "D MMMM YYYY", &t, "ru"), "Дневник/30 ноября 2026.md");
}

// ───────────── watcher ─────────────

#[test]
fn watcher_sees_external_edits() {
    let (d, _v) = vault_with("watch", &[("a.md", "first [[b]]")]);
    let (ready_tx, ready_rx) = mpsc::channel();
    let (chg_tx, chg_rx) = mpsc::channel();
    let ready_tx = std::sync::Mutex::new(ready_tx);
    let chg_tx = std::sync::Mutex::new(chg_tx);
    let sess = Session::open(
        &d,
        Vec::new(),
        Arc::new(move |s| {
            let _ = ready_tx.lock().unwrap().send(s.notes);
        }),
        Arc::new(move |rels| {
            let _ = chg_tx.lock().unwrap().send(rels);
        }),
    )
    .unwrap();
    assert_eq!(ready_rx.recv_timeout(Duration::from_secs(10)).unwrap(), 1);
    std::thread::sleep(Duration::from_millis(300));
    // A foreign edit, a new note and an edit inside a dot-folder (must be ignored).
    std::fs::write(d.join("a.md"), "second [[b]]").unwrap();
    put(&d, "b.md", "new note");
    put(&d, ".obsidian/x.json", "{}");
    let mut seen: Vec<String> = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline && !(seen.iter().any(|p| p == "a.md") && seen.iter().any(|p| p == "b.md")) {
        if let Ok(v) = chg_rx.recv_timeout(Duration::from_millis(500)) {
            seen.extend(v);
        }
    }
    assert!(seen.iter().any(|p| p == "a.md"), "{seen:?}");
    assert!(seen.iter().any(|p| p == "b.md"), "{seen:?}");
    assert!(!seen.iter().any(|p| p.contains(".obsidian")), "{seen:?}");
    let idx = sess.index.read().unwrap();
    assert_eq!(idx.notes["a.md"].text, "second [[b]]");
    assert_eq!(idx.resolve("b", "a.md").path.as_deref(), Some("b.md"));
    drop(idx);
    // A removal is noticed too.
    std::fs::remove_file(d.join("b.md")).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        if sess.index.read().unwrap().notes.get("b.md").is_none() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "removal not seen");
        let _ = chg_rx.recv_timeout(Duration::from_millis(300));
    }
    sess.close();
}

// ───────────── state files ─────────────

#[test]
fn state_files_are_whitelisted_and_live_in_notora() {
    let (d, v) = vault_with("state", &[]);
    assert!(v.write_state("../x.json", "{}").is_err());
    assert!(v.write_state("evil.json", "{}").is_err());
    assert_eq!(v.read_state("settings.json").unwrap(), None);
    v.write_state("settings.json", "{\"a\":1}").unwrap();
    assert_eq!(v.read_state("settings.json").unwrap().as_deref(), Some("{\"a\":1}"));
    assert!(d.join(".notora/settings.json").exists());
}

#[test]
fn demo_vault_is_self_consistent() {
    let d = scratch("demo");
    notora_lib::demo::create(&d).unwrap();
    let v = Vault::open(&d).unwrap();
    let idx = index_of(&v);
    assert!(idx.notes.len() >= 7);
    // Only the deliberate dead link is unresolved.
    let mut dead = Vec::new();
    for (src, n) in &idx.notes {
        for l in &n.parsed.links {
            if idx.resolve_link(l, src).is_none() {
                dead.push(l.target.clone());
            }
        }
    }
    assert_eq!(dead, vec!["Missing note".to_string()]);
}

#[test]
fn week_tokens_and_genitive_months() {
    let d = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap().and_hms_opt(9, 5, 0).unwrap();
    // ISO week 49 of 2026; the week-year can differ from the calendar year at the turn of the year.
    assert_eq!(format_moment("gggg-[W]ww", &d, "en"), "2026-W49");
    assert_eq!(format_moment("w", &d, "en"), "49");
    let j = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
    assert_eq!(format_moment("gggg-[W]ww", &j, "en"), "2026-W53");
    assert_eq!(format_moment("YYYY-MM-DD", &j, "en"), "2027-01-01");
    // Russian and Ukrainian: the genitive after a day number, the nominative on its own.
    assert_eq!(format_moment("D MMMM YYYY", &d, "ru"), "30 ноября 2026");
    assert_eq!(format_moment("dddd, D MMMM", &d, "ru"), "понедельник, 30 ноября");
    assert_eq!(format_moment("MMMM YYYY", &d, "ru"), "ноябрь 2026");
    assert_eq!(format_moment("Do MMMM", &d, "uk"), "30-й листопада");
    assert_eq!(format_moment("MMMM", &d, "uk"), "листопад");
    assert_eq!(format_moment("D MMMM", &d, "en"), "30 November");
    assert_eq!(format_moment("D [of] MMMM", &d, "ru"), "30 of ноября");
}
