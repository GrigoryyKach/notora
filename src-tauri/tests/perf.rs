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
}
