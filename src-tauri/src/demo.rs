//! The `--demo` vault: a small made-up vault for screenshots and a first look. Created in a temp or data folder,
//! never inside anything of the user's.

use std::path::Path;

pub const FILES: &[(&str, &str)] = &[
    (
        "Welcome.md",
        r##"---
tags: [start, notora]
aliases: [Home, Start here]
status: active
rating: 5
reviewed: true
created: 2026-11-28
---
# Welcome to Notora

Notora is a fast Markdown workspace. Your notes are plain `.md` files in a folder you choose, so you can always open them in any other editor.

> [!tip] Try this first
> Press `Ctrl+O` to jump to a note, `Ctrl+P` for every command, and `Ctrl+Shift+F` to search the whole vault.

## What you can do

- [x] Write in **live preview**, where syntax hides until the cursor is on the line
- [x] Link notes with [[Projects/Notora roadmap|the roadmap]] and [[Ideas/Zettelkasten]]
- [ ] Open today's note from the ribbon
- [ ] Add a [[Reading list]] entry and a #reading tag

> [!warning]- Foldable callout
> This one is collapsed until you click its title.

## A table

| Feature | Where | Shortcut |
| --- | --- | --- |
| Quick switcher | Anywhere | `Ctrl+O` |
| Command palette | Anywhere | `Ctrl+P` |
| Vault search | Left panel | `Ctrl+Shift+F` |
| Today's note | Ribbon | `Ctrl+Alt+D` |

## Math, highlights and code

The energy of a body is $E = mc^2$. This is ==highlighted==, this is ~~struck out~~, and %%this comment is hidden%% in reading mode.

```rust
fn main() {
    println!("Hello, vault!");
}
```

![[logo.svg|120]]

See also [[Cooking/Pasta#Sauce]] and a link to a [[Missing note]] that does not exist yet.

An embedded section of another note:

![[Cooking/Pasta#Sauce]]
"##,
    ),
    (
        "Projects/Notora roadmap.md",
        r##"---
tags: [project, notora/roadmap]
status: in progress
priority: 1
due: 2026-12-15
owner: "[[Welcome]]"
budget: 12000
done: false
---
# Notora roadmap

Back to [[Welcome]].

## Stages

1. Core: vault, tree, tabs, editor
2. Dataview, Bases and the start page
3. Canvases and boards
4. Calendar, PDF export, split view
5. Backup to your own Google Drive

## Open tasks

- [x] Index links, tags and headings
- [x] Rename with link updates
- [ ] Measure start-up time [due:: 2026-12-01]
- [ ] Write the README [due:: 2026-12-10]
"##,
    ),
    (
        "Projects/Reading list.md",
        r##"---
tags: [reading]
---
# Reading list

- *A Pattern Language* by Christopher Alexander #reading
- *How to Take Smart Notes* by Sönke Ahrens #reading/notes

Linked from [[Welcome]] and related to [[Ideas/Zettelkasten]].
"##,
    ),
    (
        "Ideas/Zettelkasten.md",
        r##"---
tags: [ideas, notes]
aliases: [Slip box]
---
# Zettelkasten

One idea per note, and every note links to at least one other. Compare with the [[Projects/Reading list]].

> [!note] Atomic notes
> Keep each note small enough to link to.

## Heading to link to

A paragraph that can be linked as a block. ^first-block
"##,
    ),
    (
        "Cooking/Pasta.md",
        r##"---
tags: [cooking]
servings: 2
---
# Pasta

## Sauce

Tomatoes, garlic, olive oil, basil.

## Steps

- [ ] Boil the water
- [ ] Cook for 9 minutes
- [ ] Mix with the sauce
"##,
    ),
    (
        "Daily/2026-11-30.md",
        r##"# 2026-11-30

## Plan

- [ ] Review the roadmap: [[Projects/Notora roadmap]]
- [ ] Read a chapter from the [[Reading list]]
"##,
    ),
    (
        "Templates/Daily.md",
        r##"---
tags: [daily]
---
# {{date:dddd, D MMMM YYYY}}

## Plan

- [ ]
"##,
    ),
    (
        "Templates/Meeting.md",
        r##"---
tags: [meeting]
date: {{date}}
---
# {{title}}

Time: {{time}}

## Notes
"##,
    ),
    (
        "Dataview demo.md",
        r##"---
tags: [demo]
---
# Dataview demo

Queries are plain code blocks. They are drawn as results and update when the notes change.

## Projects, as a table

```dataview
TABLE status, priority, due AS "Due", owner
FROM "Projects"
WHERE status
SORT due ASC
```

## A list of tagged notes

```dataview
LIST FROM #project OR #reading
SORT file.name ASC
```

## Open tasks

```dataview
TASK
FROM "Projects"
WHERE !completed
GROUP BY file.link
```

Inline: this note is called `= this.file.name` and the vault holds `= length(file.inlinks)` links to it.
"##,
    ),
    (
        "Query error.md",
        r##"# A query with a mistake

```dataview
TABLE status, due
FROM "Projects
WHERE status = "active"
```
"##,
    ),
    (
        "Projects/Gamma.md",
        r##"---
tags: [project]
status: active
priority: 2
due: 2026-12-20
owner: "[[Welcome]]"
budget: 4200
done: false
---
# Gamma

- [ ] Draft the brief [due:: 2026-12-05]
- [ ] Book the venue
"##,
    ),
    (
        "Projects/Delta.md",
        r##"---
tags: [project, archive]
status: done
priority: 3
due: 2026-10-01
owner: "[[Welcome]]"
budget: 800
done: true
---
# Delta

- [x] Ship it
"##,
    ),
    (
        "Projects/Projects.base",
        r##"filters:
  and:
    - file.folder == "Projects"
    - file.ext == "md"
formulas:
  budget_k: if(budget, round(budget / 1000, 1), "")
properties:
  formula.budget_k:
    displayName: Budget (k)
  due:
    displayName: Due date
views:
  - type: table
    name: All projects
    order:
      - file.name
      - status
      - priority
      - due
      - formula.budget_k
      - done
    sort:
      - property: due
        direction: ASC
  - type: cards
    name: Cards
    order:
      - file.name
      - status
      - due
      - owner
    filters: status
"##,
    ),
    (
        "Code/hello.py",
        r##"import json
from pathlib import Path


def load_notes(folder: str) -> list[dict]:
    """Read every Markdown file of a vault into a small record."""
    notes = []
    for path in sorted(Path(folder).rglob("*.md")):
        text = path.read_text(encoding="utf-8")
        notes.append({"name": path.stem, "words": len(text.split())})
    return notes


if __name__ == "__main__":
    print(json.dumps(load_notes("."), indent=2))
"##,
    ),
    (
        "Attachments/logo.svg",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="120" viewBox="0 0 120 120"><rect width="120" height="120" rx="26" fill="#19191b"/><path d="M34 86V34l52 52V34" fill="none" stroke="#d65ce0" stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/></svg>
"##,
    ),
];

/// Writes the demo vault into `dir` (created if missing). Existing demo files are overwritten.
pub fn create(dir: &Path) -> std::io::Result<()> {
    // A made-up writing history, so the start page's heat map has something to show.
    let today = chrono::Local::now().date_naive();
    let mut days = String::new();
    let mut seed: u32 = 7;
    for back in 0..170i64 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let r = (seed >> 16) % 100;
        let weekday_gap = back % 7 == 5 || back % 7 == 6;
        let n = if r < 28 || (weekday_gap && r < 60) { 0 } else { 40 + (seed >> 8) % 700 };
        if n > 0 && back > 0 {
            let d = today - chrono::Duration::days(back);
            if !days.is_empty() {
                days.push(',');
            }
            days.push_str(&format!("\"{}\":{}", d.format("%Y-%m-%d"), n));
        }
    }
    let stats = dir.join(".notora");
    std::fs::create_dir_all(&stats)?;
    std::fs::write(stats.join("stats.json"), format!("{{\"days\":{{{days}}}}}"))?;
    for (rel, text) in FILES {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&p, text)?;
    }
    Ok(())
}
