//! Performance measurements on a generated vault (`node scripts/gen-vault.mjs <folder> 10000`).
//! Not run by default. Run with:
//!   NOTORA_PERF_VAULT=<folder> cargo test --release --test perf -- --ignored --nocapture
use notora_lib::index::Index;
use notora_lib::search::{search, Options};
use notora_lib::vault::Vault;
use std::time::Instant;

#[test]
#[ignore]
fn index_and_search_on_a_big_vault() {
    let Some(dir) = std::env::var_os("NOTORA_PERF_VAULT") else {
        eprintln!("set NOTORA_PERF_VAULT to a generated vault");
        return;
    };
    let vault = Vault::open(std::path::Path::new(&dir)).unwrap();

    let t = Instant::now();
    let listed = vault.list().len();
    let list_ms = t.elapsed().as_millis();

    let t = Instant::now();
    let idx = Index::build(&vault, Vec::new());
    let build_ms = t.elapsed().as_millis();
    let words: usize = idx.notes.values().map(|n| n.parsed.words).sum();
    println!("PERF files listed: {listed} in {list_ms} ms");
    println!("PERF index: {} notes, {words} words, built in {build_ms} ms", idx.notes.len());

    let mut worst = 0u128;
    for q in ["flour water", "\"flour water\"", "tag:project", "path:Folder 003 lantern", "/note \\d+ garden/", "-draft meadow", "line:(river stone)", "zzzzqqq"] {
        let mut best = u128::MAX;
        for _ in 0..5 {
            let t = Instant::now();
            let r = search(&idx, q, &Options::default());
            let us = t.elapsed().as_micros();
            best = best.min(us);
            assert!(r.error.is_none());
        }
        worst = worst.max(best);
        let r = search(&idx, q, &Options::default());
        println!("PERF search {q:?}: {} notes, best of 5 = {:.1} ms", r.total_files, best as f64 / 1000.0);
    }
    println!("PERF slowest search (best of 5): {:.1} ms", worst as f64 / 1000.0);

    let t = Instant::now();
    let name = idx.notes.keys().next().cloned().unwrap();
    let bl = idx.backlinks(&name);
    println!("PERF backlinks of one note: {} linked, {} unlinked in {} ms", bl.linked.len(), bl.unlinked.len(), t.elapsed().as_millis());

    let t = Instant::now();
    let tags = idx.tags();
    println!("PERF tags: {} in {} ms; unresolved links: {}", tags.len(), t.elapsed().as_millis(), idx.unresolved_count());

    // ── N2: Dataview, Bases, start page ──
    use notora_lib::bases::run_base;
    use notora_lib::dql::run_query;
    use notora_lib::stats::start_stats;
    let queries = [
        "TABLE file.mtime, status FROM #project WHERE status = \"open\" SORT file.name ASC",
        "TABLE created, length(file.outlinks) AS links FROM #daily WHERE created > date(\"2026-02-01\") SORT created DESC LIMIT 50",
        "LIST FROM \"Folder 003\" WHERE contains(file.name, \"a\") SORT file.mtime DESC",
        "TASK FROM #review WHERE !completed LIMIT 100",
        "TABLE rows.file.name AS names FROM #idea GROUP BY status",
        "TABLE length(file.inlinks) AS inl FROM #reading SORT length(file.inlinks) DESC LIMIT 20",
    ];
    let this = idx.notes.keys().next().cloned().unwrap();
    let mut worst_q = 0u128;
    for q in queries {
        let mut best = u128::MAX;
        for _ in 0..5 {
            let t = Instant::now();
            let r = run_query(&idx, q, &this);
            assert!(r.error.is_none(), "{q}: {:?}", r.error);
            best = best.min(t.elapsed().as_micros());
        }
        worst_q = worst_q.max(best);
        let r = run_query(&idx, q, &this);
        println!("PERF dql {:?}: {} rows, best of 5 = {:.1} ms", &q[..q.len().min(60)], r.total, best as f64 / 1000.0);
    }
    println!("PERF dql slowest typical query: {:.1} ms", worst_q as f64 / 1000.0);
    // Opening a note with five queries: they run one after another.
    let t = Instant::now();
    for q in queries.iter().take(5) {
        let _ = run_query(&idx, q, &this);
    }
    println!("PERF five queries in a row (cold backlink cache is warm after the first): {} ms", t.elapsed().as_millis());
    let yaml = "filters: file.folder != \"\"
formulas:
  n: length(file.outlinks)
views:
  - type: table
    name: All
    order: [file.name, status, created, formula.n]
    sort:
      - property: file.name
        direction: ASC
";
    let mut best = u128::MAX;
    let mut rows = 0;
    for _ in 0..5 {
        let t = Instant::now();
        let r = run_base(&idx, "All.base", yaml, 0);
        assert!(r.error.is_none(), "{:?}", r.error);
        rows = r.rows.len();
        best = best.min(t.elapsed().as_micros());
    }
    println!("PERF base with {rows} rows: best of 5 = {:.1} ms", best as f64 / 1000.0);
    let mut best = u128::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        let s = start_stats(&idx, "2026-11-30", 0);
        assert!(s.notes > 0);
        best = best.min(t.elapsed().as_micros());
    }
    println!("PERF start page stats: best of 5 = {:.1} ms", best as f64 / 1000.0);
}
