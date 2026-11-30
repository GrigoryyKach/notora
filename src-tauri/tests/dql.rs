//! The Dataview query language and Bases on a fixture vault: every clause and function, inline fields,
//! FLATTEN and GROUP BY, parse errors, and live updates after a file changes.
use notora_lib::bases::run_base;
use notora_lib::dql::{run_inline, run_query, QueryOut};
use notora_lib::index::Index;
use notora_lib::vault::Vault;
use serde_json::Value as J;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("notora-dql-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

const FILES: &[(&str, &str)] = &[
    (
        "People/Alice.md",
        "---\ntags: [person, team/eng]\nage: 30\njoined: 2020-01-15\nmanager: \"[[Bob]]\"\n---\n# Alice\nrole:: Engineer\nFavourite Color:: blue\nWorks on [[Projects/Alpha]] with (mood:: 7) energy.\n- [ ] call Dan [due:: 2030-03-01]\n",
    ),
    ("People/Bob.md", "---\ntags: [person]\nage: 45\njoined: 2018-06-01\naliases: [Robert]\n---\nrole:: Manager\nSee [[Alice]].\n"),
    ("People/Carol.md", "---\ntags: [person, team/eng]\nage: 28\n---\nHi [[Alice]] and #inline-tag\n"),
    (
        "Projects/Alpha.md",
        "---\ntags: [project]\nstatus: active\ndue: 2030-01-01\nowner: \"[[Alice]]\"\nbudget: 1200.5\n---\nLead [[Alice]].\n- [ ] write spec [due:: 2030-01-02]\n- [x] kickoff\n- [ ] review (due:: 2020-01-01)\n",
    ),
    ("Projects/Beta.md", "---\ntags: [project]\nstatus: done\nowner: \"[[Bob]]\"\nbudget: 300\n---\n- [x] ship\n"),
    ("Journal/2026-01-05.md", "---\nmood: 3\n---\nmonday\n"),
    ("Journal/2026-01-06.md", "---\nmood: 5\n---\ntuesday\n"),
    ("Journal/2026-01-07.md", "---\nmood: 4\n---\nwednesday\n"),
    ("Inbox.md", "Links: [[Alice]] and [[Missing]]\n"),
];

fn fixture(name: &str) -> (PathBuf, Vault, Index) {
    let d = scratch(name);
    for (p, t) in FILES {
        put(&d, p, t);
    }
    let v = Vault::open(&d).unwrap();
    let idx = Index::build(&v, Vec::new());
    (d, v, idx)
}

/// A cell as plain text: links by name, dates and durations as shown, lists joined with a comma.
fn text(v: &J) -> String {
    match v {
        J::Null => String::new(),
        J::String(s) => s.clone(),
        J::Array(a) => a.iter().map(text).collect::<Vec<_>>().join(","),
        J::Object(o) => match o.get("t").and_then(|t| t.as_str()) {
            Some("link") => o["name"].as_str().unwrap_or("").to_string(),
            Some("date") | Some("dur") => o["v"].as_str().unwrap_or("").to_string(),
            Some("task") => o["text"].as_str().unwrap_or("").to_string(),
            _ => "[object]".into(),
        },
        other => other.to_string(),
    }
}

fn run(idx: &Index, q: &str) -> QueryOut {
    let o = run_query(idx, q, "Inbox.md");
    assert!(o.error.is_none(), "query failed: {q}: {:?}", o.error);
    o
}

fn col(o: &QueryOut, i: usize) -> Vec<String> {
    o.rows.iter().map(|r| text(&r[i])).collect()
}

fn names(idx: &Index, q: &str) -> Vec<String> {
    col(&run(idx, q), 0)
}

/// The value of one expression, for the function tests.
fn val(idx: &Index, expr: &str) -> String {
    let o = run(idx, &format!("TABLE WITHOUT ID {expr} FROM \"People/Alice.md\""));
    text(&o.rows[0][0])
}

#[test]
fn table_list_and_sources() {
    let (_d, _v, idx) = fixture("sources");
    let o = run(&idx, "TABLE age FROM #person SORT age DESC");
    assert_eq!(o.headers, vec!["File", "age"]);
    assert_eq!(col(&o, 0), ["Bob", "Alice", "Carol"]);
    assert_eq!(col(&o, 1), ["45", "30", "28"]);
    assert_eq!(names(&idx, "LIST FROM \"People\" WHERE age > 29"), ["Alice", "Bob"]);
    assert_eq!(names(&idx, "LIST FROM #team/eng"), ["Alice", "Carol"]);
    assert_eq!(names(&idx, "LIST FROM #team"), ["Alice", "Carol"], "a parent tag matches nested tags");
    assert_eq!(names(&idx, "LIST FROM #person AND -#team/eng"), ["Bob"]);
    assert_eq!(names(&idx, "LIST FROM #project OR \"Journal\""), ["2026-01-05", "2026-01-06", "2026-01-07", "Alpha", "Beta"]);
    assert_eq!(names(&idx, "LIST FROM (#person OR #project) AND -\"Projects\""), ["Alice", "Bob", "Carol"]);
    assert_eq!(names(&idx, "LIST FROM [[Alice]]"), ["Inbox", "Bob", "Carol", "Alpha"]);
    assert_eq!(names(&idx, "LIST FROM outgoing([[Inbox]])"), ["Alice"]);
    assert_eq!(names(&idx, "LIST FROM \"People/Bob.md\""), ["Bob"], "a file path is a source too");
    assert_eq!(names(&idx, "LIST").len(), 9, "no FROM means every note");
    assert_eq!(names(&idx, "list from #PERSON where AGE > 40"), ["Bob"], "keywords and tags ignore case");
}

#[test]
fn list_with_a_value_and_without_id() {
    let (_d, _v, idx) = fixture("list");
    let o = run(&idx, "LIST age FROM #person SORT age");
    assert_eq!(col(&o, 0), ["Carol", "Alice", "Bob"]);
    assert_eq!(col(&o, 1), ["28", "30", "45"]);
    let o = run(&idx, "LIST WITHOUT ID file.name FROM #person SORT file.name");
    assert_eq!(o.rows.len(), 3);
    assert_eq!(o.rows[0].len(), 1);
    assert_eq!(col(&o, 0), ["Alice", "Bob", "Carol"]);
    let o = run(&idx, "TABLE WITHOUT ID file.name AS Name, age FROM #person SORT age LIMIT 2");
    assert_eq!(o.headers, vec!["Name", "age"]);
    assert_eq!(col(&o, 0), ["Carol", "Alice"]);
}

#[test]
fn implicit_file_fields() {
    let (_d, _v, idx) = fixture("filefields");
    let q = |expr: &str| val(&idx, expr);
    assert_eq!(q("file.name"), "Alice");
    assert_eq!(q("file.path"), "People/Alice.md");
    assert_eq!(q("file.folder"), "People");
    assert_eq!(q("file.ext"), "md");
    assert_eq!(q("file.size > 100"), "true");
    assert_eq!(q("file.link"), "Alice");
    assert_eq!(q("file.tags"), "#person,#team,#team/eng");
    assert_eq!(q("file.etags"), "#person,#team/eng");
    assert_eq!(q("length(file.inlinks)"), "4");
    assert_eq!(q("file.outlinks"), "Alpha");
    assert_eq!(q("length(file.tasks)"), "1");
    assert_eq!(q("file.mtime > date(\"2020-01-01\")"), "true");
    assert_eq!(q("file.cday <= date(today)"), "true");
    let (_d2, _v2, idx2) = fixture("filefields2");
    let o = run(&idx2, "TABLE file.day FROM \"Journal\" SORT file.name");
    assert_eq!(col(&o, 1), ["2026-01-05", "2026-01-06", "2026-01-07"]);
    assert_eq!(col(&run(&idx2, "TABLE file.aliases FROM \"People/Bob.md\""), 1), ["Robert"]);
}

#[test]
fn frontmatter_and_inline_fields() {
    let (_d, _v, idx) = fixture("fields");
    let o = run(&idx, "TABLE role FROM \"People\" SORT file.name");
    assert_eq!(col(&o, 1), ["Engineer", "Manager", ""]);
    // A key with spaces is reached by its normalised name, and a bracketed field counts.
    assert_eq!(val(&idx, "favourite-color"), "blue");
    assert_eq!(val(&idx, "mood + 1"), "8");
    // Frontmatter links resolve to links; dates in frontmatter are dates.
    assert_eq!(val(&idx, "manager"), "Bob");
    assert_eq!(val(&idx, "manager.age"), "45");
    assert_eq!(val(&idx, "typeof(joined)"), "date");
    assert_eq!(val(&idx, "joined.year"), "2020");
    assert_eq!(val(&idx, "joined.month"), "1");
    assert_eq!(names(&idx, "LIST FROM \"Projects\" WHERE owner = [[Alice]]"), ["Alpha"]);
    assert_eq!(names(&idx, "LIST FROM \"Projects\" WHERE owner.age > 40"), ["Beta"]);
    assert_eq!(names(&idx, "LIST WHERE age").len(), 3);
    assert_eq!(names(&idx, "LIST WHERE !age AND file.folder = \"\"").len(), 1);
}

#[test]
fn dates_and_durations() {
    let (_d, _v, idx) = fixture("dates");
    assert_eq!(names(&idx, "LIST FROM \"People\" WHERE joined < date(\"2019-01-01\")"), ["Bob"]);
    assert_eq!(val(&idx, "dur(\"1 day\") = dur(\"24 hours\")"), "true");
    assert_eq!(val(&idx, "dur(\"2 days 3 hours\")"), "2 days, 3 hours");
    assert_eq!(val(&idx, "dur(\"2 weeks\")"), "2 weeks");
    assert_eq!(val(&idx, "date(\"2026-01-10\") - date(\"2026-01-08\")"), "2 days");
    assert_eq!(val(&idx, "date(\"2026-01-10\") + dur(\"1 week\")"), "2026-01-17");
    assert_eq!(val(&idx, "(date(\"2026-01-10\") - date(\"2026-01-08\")).days"), "2");
    assert_eq!(val(&idx, "striptime(date(\"2026-01-10T12:30:00\"))"), "2026-01-10");
    assert_eq!(val(&idx, "dateformat(date(\"2026-03-04\"), \"yyyy/MM/dd\")"), "2026/03/04");
    assert_eq!(val(&idx, "date(\"2026-03-04\").weekday"), "3");
    assert_eq!(val(&idx, "date(eoy) > date(som)"), "true");
    assert_eq!(val(&idx, "date(tomorrow) - date(today)"), "1 day");
    assert_eq!(val(&idx, "date(\"not a date\")"), "");
}

#[test]
fn operators_and_functions() {
    let (_d, _v, idx) = fixture("functions");
    let q = |e: &str| val(&idx, e);
    assert_eq!(q("1 + 2 * 3"), "7");
    assert_eq!(q("(1 + 2) * 3"), "9");
    assert_eq!(q("7 % 4"), "3");
    assert_eq!(q("10 / 4"), "2.5");
    assert_eq!(q("-age"), "-30");
    assert_eq!(q("\"a\" + \"b\""), "ab");
    assert_eq!(q("\"n=\" + 5"), "n=5");
    assert_eq!(q("age >= 30 and age < 31"), "true");
    assert_eq!(q("age = 1 or age = 30"), "true");
    assert_eq!(q("!(age = 30)"), "false");
    assert_eq!(q("age != 30"), "false");
    assert_eq!(q("length(\"héllo\")"), "5");
    assert_eq!(q("length([1,2,3])"), "3");
    assert_eq!(q("contains(\"hello\", \"ell\")"), "true");
    assert_eq!(q("contains(\"hello\", \"ELL\")"), "false");
    assert_eq!(q("icontains(\"hello\", \"ELL\")"), "true");
    assert_eq!(q("econtains([\"a\",\"b\"], \"a\")"), "true");
    assert_eq!(q("contains(file.tags, \"#person\")"), "true");
    assert_eq!(q("round(2.567, 1)"), "2.6");
    assert_eq!(q("round(2.5)"), "3");
    assert_eq!(q("floor(2.9) + ceil(2.1)"), "5");
    assert_eq!(q("abs(-4)"), "4");
    assert_eq!(q("min(3, 1, 2) + max([4, 9])"), "10");
    assert_eq!(q("sum([1,2,3])"), "6");
    assert_eq!(q("average([2,4])"), "3");
    assert_eq!(q("choice(age > 20, \"adult\", \"minor\")"), "adult");
    assert_eq!(q("default(nothing, \"x\")"), "x");
    assert_eq!(q("lower(\"AbC\") + upper(\"AbC\")"), "abcABC");
    assert_eq!(q("replace(\"a-b-c\", \"-\", \"+\")"), "a+b+c");
    assert_eq!(q("regexreplace(\"abc123\", \"[0-9]+\", \"#\")"), "abc#");
    assert_eq!(q("regextest(\"^a\", \"abc\")"), "true");
    assert_eq!(q("regexmatch(\"a.c\", \"abc\")"), "true");
    assert_eq!(q("regexmatch(\"a\", \"abc\")"), "false");
    assert_eq!(q("join(split(\"a,b,c\", \",\"), \"/\")"), "a/b/c");
    assert_eq!(q("join([1,2])"), "1, 2");
    assert_eq!(q("substring(\"hello\", 1, 3)"), "el");
    assert_eq!(q("startswith(\"hello\", \"he\") and endswith(\"hello\", \"lo\")"), "true");
    assert_eq!(q("truncate(\"abcdefghij\", 6)"), "abc...");
    assert_eq!(q("number(\"abc 42 x\")"), "42");
    assert_eq!(q("string(12)"), "12");
    assert_eq!(q("typeof(age) + typeof(role) + typeof(file.link)"), "numberstringlink");
    assert_eq!(q("sort([3,1,2])"), "1,2,3");
    assert_eq!(q("reverse([1,2,3])"), "3,2,1");
    assert_eq!(q("unique([1,1,2])"), "1,2");
    assert_eq!(q("flat([ [1,2], [3] ])"), "1,2,3");
    assert_eq!(q("nonnull([1, null, 2])"), "1,2");
    assert_eq!(q("filter([1,2,3,4], (x) => x > 2)"), "3,4");
    assert_eq!(q("map([1,2,3], (x) => x * 2)"), "2,4,6");
    assert_eq!(q("filter([1,2,3,4], x => x % 2 = 0)"), "2,4");
    assert_eq!(q("any([1,2], (x) => x > 1) and all([1,2], (x) => x > 0) and none([1,2], (x) => x > 5)"), "true");
    assert_eq!(q("[10,20,30][1]"), "20");
    assert_eq!(q("[10,20,30][-1]"), "30");
    assert_eq!(q("object(\"a\", 1).a"), "1");
    assert_eq!(q("link(\"Bob\")"), "Bob");
    assert_eq!(q("link(\"Bob\", \"the boss\")"), "the boss");
    assert_eq!(q("this.file.name"), "Inbox");
    assert_eq!(q("[1,2] + [3]"), "1,2,3");
    assert_eq!(q("null = null"), "true");
    assert_eq!(q("nothing.deeper.still"), "");
}

#[test]
fn sort_limit_flatten_and_group() {
    let (_d, _v, idx) = fixture("shape");
    assert_eq!(names(&idx, "LIST FROM \"Journal\" SORT mood DESC LIMIT 2"), ["2026-01-06", "2026-01-07"]);
    assert_eq!(names(&idx, "LIST FROM #person SORT file.folder ASC, age DESC"), ["Bob", "Alice", "Carol"]);
    assert_eq!(names(&idx, "LIST FROM \"Journal\" SORT mood ASC LIMIT 1 + 1").len(), 2);

    // FLATTEN turns each element of a list into its own row, and a null or empty list removes the row.
    let o = run(&idx, "TABLE t FROM #person FLATTEN file.tags AS t SORT file.name, t");
    assert_eq!(o.rows.len(), 8, "Alice 3 tags, Bob 1, Carol 4 (an inline tag too)");
    assert_eq!(col(&o, 1)[0], "#person");
    let o = run(&idx, "LIST FROM \"Projects\" FLATTEN file.aliases AS a");
    assert_eq!(o.rows.len(), 0);
    let o = run(&idx, "TABLE WITHOUT ID x FROM \"Journal\" FLATTEN mood AS x SORT x");
    assert_eq!(col(&o, 0), ["3", "4", "5"], "a single value is kept as one row");

    // GROUP BY makes rows of groups with `key` and `rows`.
    let o = run(&idx, "TABLE length(rows) AS n, rows.file.name AS who FROM #person GROUP BY file.folder");
    assert_eq!(o.headers, vec!["file.folder", "n", "who"]);
    assert_eq!(o.rows.len(), 1);
    assert_eq!(text(&o.rows[0][0]), "People");
    assert_eq!(text(&o.rows[0][1]), "3");
    assert_eq!(text(&o.rows[0][2]), "Alice,Bob,Carol");
    let o = run(&idx, "TABLE rows.file.name AS names FROM #project GROUP BY status AS s");
    assert_eq!(o.headers, vec!["s", "names"]);
    assert_eq!(col(&o, 0), ["active", "done"], "groups come out sorted by their key");
    assert_eq!(col(&o, 1), ["Alpha", "Beta"]);
    let o = run(&idx, "TABLE sum(rows.budget) AS total FROM #project GROUP BY file.folder");
    assert_eq!(col(&o, 1), ["1500.5"]);
    let o = run(&idx, "LIST length(rows) FROM \"Journal\" GROUP BY file.folder");
    assert_eq!(col(&o, 1), ["3"]);
    assert_eq!(names(&idx, "LIST FROM #person GROUP BY file.folder WHERE length(rows) > 5").len(), 0, "WHERE after GROUP BY filters groups");
}

#[test]
fn tasks() {
    let (_d, _v, idx) = fixture("tasks");
    let open = col(&run(&idx, "TASK FROM \"Projects\" WHERE !completed"), 0);
    assert_eq!(open, ["write spec [due:: 2030-01-02]", "review (due:: 2020-01-01)"]);
    assert_eq!(run(&idx, "TASK WHERE completed").rows.len(), 2);
    assert_eq!(run(&idx, "TASK").rows.len(), 5);
    let late = col(&run(&idx, "TASK WHERE !completed AND due < date(today)"), 0);
    assert_eq!(late, ["review (due:: 2020-01-01)"], "inline fields of a task are fields of the row");
    assert_eq!(col(&run(&idx, "TASK WHERE contains(text, \"call\")"), 0).len(), 1);
    assert_eq!(col(&run(&idx, "TASK WHERE file.name = \"Beta\""), 0), ["ship"]);
    let o = run(&idx, "TASK FROM \"Projects\" GROUP BY file.link");
    let groups = o.groups.expect("grouped tasks");
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0]["tasks"].as_array().unwrap().len(), 3);
    let o = run(&idx, "TASK SORT due DESC LIMIT 1 WHERE due");
    assert_eq!(o.rows.len(), 1);
}

#[test]
fn calendar() {
    let (_d, _v, idx) = fixture("calendar");
    let o = run(&idx, "CALENDAR file.day FROM \"Journal\"");
    assert_eq!(o.kind, "calendar");
    assert_eq!(col(&o, 0), ["2026-01-05", "2026-01-06", "2026-01-07"]);
    assert_eq!(col(&o, 1).len(), 3);
    assert_eq!(run(&idx, "CALENDAR joined FROM #person").rows.len(), 2, "rows whose value is not a date are left out");
}

#[test]
fn inline_queries() {
    let (_d, _v, idx) = fixture("inline");
    let r = run_inline(&idx, "this.file.name", "People/Alice.md");
    assert_eq!(r["ok"], true);
    assert_eq!(r["value"], "Alice");
    let r = run_inline(&idx, "age * 2", "People/Alice.md");
    assert_eq!(r["value"], 60);
    let r = run_inline(&idx, "length(", "People/Alice.md");
    assert_eq!(r["ok"], false);
}

#[test]
fn parse_errors_are_readable_and_never_panic() {
    let (_d, _v, idx) = fixture("errors");
    let err = |q: &str| run_query(&idx, q, "Inbox.md").error.unwrap_or_else(|| panic!("no error for {q:?}"));
    let e = err("TABEL age FROM #x");
    assert!(e.message.contains("starts with TABLE"), "{}", e.message);
    assert_eq!((e.line, e.col), (1, 1));
    let e = err("TABLE age FROM");
    assert!(e.message.contains("FROM needs a source"), "{}", e.message);
    let e = err("LIST WHERE age >");
    assert!(e.message.contains("incomplete"), "{}", e.message);
    let e = err("LIST FROM #a\nWHERE name = \"open");
    assert!(e.message.contains("not closed"), "{}", e.message);
    assert_eq!(e.line, 2);
    assert_eq!(e.col, 14);
    let e = err("TABLE a
FROM \"x
WHERE s = \"y\"");
    assert_eq!((e.line, e.col), (2, 6), "an unclosed string is reported where it starts");
    let e = err("LIST FROM \"x\" BANANA y");
    assert!(e.message.contains("unexpected 'BANANA'"), "{}", e.message);
    assert_eq!(e.col, 15);
    let e = err("TABLE a, FROM \"x\"");
    assert!(!e.message.is_empty());
    let e = err("TABLE (1 + FROM #x");
    assert!(!e.message.is_empty());
    let e = err("LIST FROM [[open");
    assert!(e.message.contains("not closed"), "{}", e.message);
    let e = err("LIST FROM \"a\" FROM \"b\"");
    assert!(e.message.contains("only one FROM"), "{}", e.message);
    let e = err("GROUP BY x");
    assert!(e.message.contains("starts with"), "{}", e.message);
    let e = err("CALENDAR");
    assert!(e.message.contains("CALENDAR needs"), "{}", e.message);
    let e = err("LIST FROM outgoing(x)");
    assert!(e.message.contains("outgoing()"), "{}", e.message);
    let e = err("LIST WHERE a ? b");
    assert!(e.message.contains("unexpected character"), "{}", e.message);
    // Whatever is typed, the engine answers with a result or an error, and never panics.
    for junk in ["", " ", "TABLE", "LIST FROM", "((((", "LIST WHERE )", "TABLE \"", "LIST FROM #", "LIST LIMIT", "TASK GROUP", "LIST FLATTEN", "LIST SORT", "LIST WHERE 1 +", "TABLE é, ü FROM \"é\"", "LIST WHERE [[", "TABLE a AS"] {
        let _ = run_query(&idx, junk, "Inbox.md");
    }
}

#[test]
fn a_query_sees_a_file_change_after_the_index_is_updated() {
    let (d, v, mut idx) = fixture("live");
    let q = "LIST FROM #person WHERE age > 40";
    assert_eq!(names(&idx, q), ["Bob"]);
    let before = run(&idx, q);
    assert!(before.touched.iter().any(|p| p == "People/Bob.md"), "the result says which notes it read");
    put(&d, "People/Carol.md", "---\ntags: [person]\nage: 50\n---\nhi\n");
    idx.update_file(&v, "People/Carol.md");
    assert_eq!(names(&idx, q), ["Bob", "Carol"]);
    // A new note and a deleted note show up too, and so do links (the backlink cache is dropped).
    put(&d, "People/Dan.md", "---\ntags: [person]\nage: 60\n---\n[[Bob]]\n");
    idx.update_file(&v, "People/Dan.md");
    assert_eq!(names(&idx, q), ["Bob", "Carol", "Dan"]);
    assert_eq!(names(&idx, "LIST FROM [[Bob]]"), ["Dan"]);
    std::fs::remove_file(d.join("People/Dan.md")).unwrap();
    idx.update_file(&v, "People/Dan.md");
    assert_eq!(names(&idx, q), ["Bob", "Carol"]);
    assert_eq!(names(&idx, "LIST FROM [[Bob]]").len(), 0);
}

// ───────────── Bases ─────────────

fn base(idx: &Index, yaml: &str, view: usize) -> notora_lib::bases::BaseOut {
    run_base(idx, "Tasks.base", yaml, view)
}

fn cells(o: &notora_lib::bases::BaseOut, c: usize) -> Vec<String> {
    o.rows.iter().map(|r| text(&r.cells[c])).collect()
}

#[test]
fn base_filters_columns_sort_and_limit() {
    let (_d, _v, idx) = fixture("bases");
    let o = base(&idx, "views:\n  - type: table\n    name: People\n    filters:\n      and:\n        - file.folder == \"People\"\n        - age > 29\n    order: [file.name, age, note.role]\n    sort:\n      - property: age\n        direction: DESC\n", 0);
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!(o.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Name", "Age", "Role"]);
    assert_eq!(o.columns.iter().map(|c| c.editable).collect::<Vec<_>>(), [false, true, true]);
    assert_eq!(cells(&o, 0), ["Bob", "Alice"]);
    assert_eq!(cells(&o, 1), ["45", "30"]);
    assert_eq!(cells(&o, 2), ["Manager", "Engineer"], "inline fields count as properties");
    assert_eq!(o.rows[0].raw[1], serde_json::json!(45));
    assert_eq!(o.rows[0].path, "People/Bob.md");

    let o = base(&idx, "filters:\n  or:\n    - file.hasTag(\"project\")\n    - file.inFolder(\"Journal\")\nviews:\n  - type: table\n    name: A\n    order: [file.name]\n    limit: 2\n", 0);
    assert_eq!(o.total, 5);
    assert_eq!(cells(&o, 0), ["2026-01-05", "2026-01-06"]);

    let o = base(&idx, "filters:\n  not:\n    - file.hasTag(\"person\")\nviews:\n  - type: table\n    name: A\n    filters: 'file.folder != \"Journal\" && status == \"done\" || file.name == \"Inbox\"'\n    order: [file.name, status]\n", 0);
    assert_eq!(cells(&o, 0), ["Inbox", "Beta"]);

    let o = base(&idx, "views:\n  - type: table\n    name: x\n    filters: file.name.contains(\"a\")\n    order: [file.name]\n", 0);
    assert_eq!(cells(&o, 0).len(), 3, "method calls work: Carol, Alpha, Beta and the journal notes have no a");
}

#[test]
fn base_formulas_and_display_names() {
    let (_d, _v, idx) = fixture("bases2");
    let yaml = "formulas:\n  double: budget * 2\n  label: 'file.name + \" (\" + status + \")\"'\n  nested: formula.double + 1\nproperties:\n  formula.double:\n    displayName: Twice\nfilters: file.folder == \"Projects\"\nviews:\n  - type: cards\n    name: Cards\n    order: [file.name, formula.double, formula.label, formula.nested]\n    sort:\n      - property: formula.double\n        direction: ASC\n";
    let o = base(&idx, yaml, 0);
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!(o.columns[1].name, "Twice");
    assert!(!o.columns[1].editable);
    assert_eq!(cells(&o, 0), ["Beta", "Alpha"]);
    assert_eq!(cells(&o, 1), ["600", "2401"]);
    assert_eq!(cells(&o, 2), ["Beta (done)", "Alpha (active)"]);
    assert_eq!(cells(&o, 3), ["601", "2402"]);
    assert_eq!(o.views[0].kind, "cards");
}

#[test]
fn base_views_and_errors() {
    let (_d, _v, idx) = fixture("bases3");
    let o = base(&idx, "views:\n  - type: table\n    name: One\n  - type: cards\n    name: Two\n    filters: age > 40\n", 1);
    assert_eq!(o.views.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
    assert_eq!(o.view, 1);
    assert_eq!(cells(&o, 0), ["Bob"]);
    // An empty base shows every note in one table.
    let o = base(&idx, "", 0);
    assert!(o.error.is_none());
    assert_eq!(o.total, 9);
    // Errors are messages, not panics.
    for (yaml, needle) in [
        ("views: [", "not valid YAML"),
        ("- a\n- b\n", "mapping"),
        ("views: 3\n", "must be a list"),
        ("filters: 'age >'\nviews: []\n", "filter"),
        ("filters:\n  maybe: [x]\n", "unknown filter operator"),
        ("formulas:\n  f: '1 +'\n", "formula \"f\""),
        ("views:\n  - type: map\n    name: M\n", "table and cards"),
    ] {
        let o = base(&idx, yaml, 0);
        let e = o.error.unwrap_or_else(|| panic!("no error for {yaml:?}"));
        assert!(e.contains(needle), "{yaml:?} -> {e}");
        assert!(o.rows.is_empty());
    }
}

#[test]
fn the_demo_vault_queries_and_base_work() {
    let d = scratch("demo");
    notora_lib::demo::create(&d).unwrap();
    let v = Vault::open(&d).unwrap();
    let idx = Index::build(&v, Vec::new());
    let o = run_query(&idx, "TABLE status, priority, due AS \"Due\", owner\nFROM \"Projects\"\nWHERE status\nSORT due ASC", "Dataview demo.md");
    assert!(o.error.is_none());
    assert_eq!(o.rows.len(), 3, "the roadmap, Gamma and Delta have a status; the reading list has none");
    let o = run_query(&idx, "TABLE status, due\nFROM \"Projects\nWHERE status = \"active\"", "Query error.md");
    assert!(o.error.is_some(), "the demo's broken query must report an error");
    let base = std::fs::read_to_string(d.join("Projects/Projects.base")).unwrap();
    let b = run_base(&idx, "Projects/Projects.base", &base, 0);
    assert!(b.error.is_none(), "{:?}", b.error);
    assert_eq!(b.views.len(), 2);
    assert_eq!(b.total, 4);
    let b = run_base(&idx, "Projects/Projects.base", &base, 1);
    assert!(b.error.is_none());
    assert_eq!(b.rows.len(), 3);
}
