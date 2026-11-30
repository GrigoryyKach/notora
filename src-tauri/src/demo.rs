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
        "Canvas/Sketch.excalidraw",
        r####"{
  "type": "excalidraw",
  "version": 2,
  "source": "notora",
  "elements": [
    {
      "id": "el01",
      "type": "text",
      "x": 40,
      "y": 20,
      "width": 257.40000000000003,
      "height": 45.0,
      "angle": 0,
      "strokeColor": "#1971c2",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "text": "Notora canvas",
      "originalText": "Notora canvas",
      "fontSize": 36,
      "fontFamily": 5,
      "textAlign": "left",
      "verticalAlign": "top",
      "containerId": null,
      "lineHeight": 1.25,
      "autoResize": true
    },
    {
      "id": "el02",
      "type": "text",
      "x": 40,
      "y": 70,
      "width": 374.00000000000006,
      "height": 50.0,
      "angle": 0,
      "strokeColor": "#495057",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "text": "Sketch an idea, link it to a note,\nembed a note or an image.",
      "originalText": "Sketch an idea, link it to a note,\nembed a note or an image.",
      "fontSize": 20,
      "fontFamily": 5,
      "textAlign": "left",
      "verticalAlign": "top",
      "containerId": null,
      "lineHeight": 1.25,
      "autoResize": true
    },
    {
      "id": "el03",
      "type": "rectangle",
      "x": 60,
      "y": 170,
      "width": 190,
      "height": 90,
      "angle": 0,
      "strokeColor": "#2f9e44",
      "backgroundColor": "#b2f2bb",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": {
        "type": 3
      },
      "isDeleted": false,
      "boundElements": [],
      "link": "[[Projects/Notora roadmap]]",
      "locked": false
    },
    {
      "id": "el04",
      "type": "text",
      "x": 86,
      "y": 196,
      "width": 143.0,
      "height": 50.0,
      "angle": 0,
      "strokeColor": "#1e1e1e",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "text": "Roadmap\n(linked note)",
      "originalText": "Roadmap\n(linked note)",
      "fontSize": 20,
      "fontFamily": 5,
      "textAlign": "left",
      "verticalAlign": "top",
      "containerId": null,
      "lineHeight": 1.25,
      "autoResize": true
    },
    {
      "id": "el05",
      "type": "ellipse",
      "x": 340,
      "y": 160,
      "width": 170,
      "height": 110,
      "angle": 0,
      "strokeColor": "#e8590c",
      "backgroundColor": "#ffd8a8",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false
    },
    {
      "id": "el06",
      "type": "text",
      "x": 380,
      "y": 198,
      "width": 61.60000000000001,
      "height": 35.0,
      "angle": 0,
      "strokeColor": "#1e1e1e",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "text": "Edit",
      "originalText": "Edit",
      "fontSize": 28,
      "fontFamily": 5,
      "textAlign": "left",
      "verticalAlign": "top",
      "containerId": null,
      "lineHeight": 1.25,
      "autoResize": true
    },
    {
      "id": "el07",
      "type": "diamond",
      "x": 580,
      "y": 150,
      "width": 190,
      "height": 130,
      "angle": 0,
      "strokeColor": "#9c36b5",
      "backgroundColor": "#eebefa",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false
    },
    {
      "id": "el08",
      "type": "text",
      "x": 632,
      "y": 198,
      "width": 71.5,
      "height": 32.5,
      "angle": 0,
      "strokeColor": "#1e1e1e",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "text": "Ship?",
      "originalText": "Ship?",
      "fontSize": 26,
      "fontFamily": 5,
      "textAlign": "left",
      "verticalAlign": "top",
      "containerId": null,
      "lineHeight": 1.25,
      "autoResize": true
    },
    {
      "id": "el09",
      "type": "arrow",
      "x": 252,
      "y": 215,
      "width": 86,
      "height": 0,
      "angle": 0,
      "strokeColor": "#1e1e1e",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": {
        "type": 2
      },
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "points": [
        [
          0,
          0
        ],
        [
          86,
          0
        ]
      ],
      "lastCommittedPoint": null,
      "startBinding": null,
      "endBinding": null,
      "startArrowhead": null,
      "endArrowhead": "arrow"
    },
    {
      "id": "el10",
      "type": "arrow",
      "x": 512,
      "y": 215,
      "width": 66,
      "height": 0,
      "angle": 0,
      "strokeColor": "#1e1e1e",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": {
        "type": 2
      },
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "points": [
        [
          0,
          0
        ],
        [
          66,
          0
        ]
      ],
      "lastCommittedPoint": null,
      "startBinding": null,
      "endBinding": null,
      "startArrowhead": null,
      "endArrowhead": "arrow"
    },
    {
      "id": "el11",
      "type": "arrow",
      "x": 675,
      "y": 282,
      "width": 0,
      "height": 70,
      "angle": 0,
      "strokeColor": "#1e1e1e",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": {
        "type": 2
      },
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "points": [
        [
          0,
          0
        ],
        [
          0,
          70
        ]
      ],
      "lastCommittedPoint": null,
      "startBinding": null,
      "endBinding": null,
      "startArrowhead": null,
      "endArrowhead": "arrow"
    },
    {
      "id": "el12",
      "type": "rectangle",
      "x": 590,
      "y": 360,
      "width": 170,
      "height": 70,
      "angle": 0,
      "strokeColor": "#e03131",
      "backgroundColor": "#ffc9c9",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": {
        "type": 3
      },
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false
    },
    {
      "id": "el13",
      "type": "text",
      "x": 622,
      "y": 380,
      "width": 100.10000000000001,
      "height": 32.5,
      "angle": 0,
      "strokeColor": "#1e1e1e",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "text": "Release",
      "originalText": "Release",
      "fontSize": 26,
      "fontFamily": 5,
      "textAlign": "left",
      "verticalAlign": "top",
      "containerId": null,
      "lineHeight": 1.25,
      "autoResize": true
    },
    {
      "id": "el14",
      "type": "embeddable",
      "x": 40,
      "y": 330,
      "width": 440,
      "height": 290,
      "angle": 0,
      "strokeColor": "#adb5bd",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": "notora-note:Cooking/Pasta.md",
      "locked": false
    },
    {
      "id": "el15",
      "type": "image",
      "x": 810,
      "y": 170,
      "width": 120,
      "height": 120,
      "angle": 0,
      "strokeColor": "transparent",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "fileId": "logo1",
      "status": "saved",
      "scale": [
        1,
        1
      ]
    },
    {
      "id": "el16",
      "type": "text",
      "x": 808,
      "y": 300,
      "width": 128.70000000000002,
      "height": 22.5,
      "angle": 0,
      "strokeColor": "#495057",
      "backgroundColor": "transparent",
      "fillStyle": "solid",
      "strokeWidth": 2,
      "strokeStyle": "solid",
      "roughness": 1,
      "opacity": 100,
      "groupIds": [],
      "roundness": null,
      "isDeleted": false,
      "boundElements": [],
      "link": null,
      "locked": false,
      "text": "A vault image",
      "originalText": "A vault image",
      "fontSize": 18,
      "fontFamily": 5,
      "textAlign": "left",
      "verticalAlign": "top",
      "containerId": null,
      "lineHeight": 1.25,
      "autoResize": true
    }
  ],
  "appState": {
    "viewBackgroundColor": "#ffffff"
  },
  "files": {
    "logo1": {
      "mimeType": "image/svg+xml",
      "id": "logo1",
      "dataURL": "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSIxMjAiIGhlaWdodD0iMTIwIiB2aWV3Qm94PSIwIDAgMTIwIDEyMCI+PHJlY3Qgd2lkdGg9IjEyMCIgaGVpZ2h0PSIxMjAiIHJ4PSIyNiIgZmlsbD0iIzE5MTkxYiIvPjxwYXRoIGQ9Ik0zNCA4NlYzNGw1MiA1MlYzNCIgZmlsbD0ibm9uZSIgc3Ryb2tlPSIjZDY1Y2UwIiBzdHJva2Utd2lkdGg9IjkiIHN0cm9rZS1saW5lY2FwPSJyb3VuZCIgc3Ryb2tlLWxpbmVqb2luPSJyb3VuZCIvPjwvc3ZnPg==",
      "created": 1764500000000
    }
  }
}"####,
    ),
    (
        "Canvas/Roadmap map.canvas",
        r####"{
	"nodes": [
		{
			"id": "root",
			"type": "text",
			"x": 0,
			"y": -40,
			"width": 220,
			"height": 80,
			"text": "# Notora 1.0",
			"color": "6"
		},
		{
			"id": "b0",
			"type": "text",
			"x": 300,
			"y": -308,
			"width": 200,
			"height": 56,
			"text": "**Editor**",
			"color": "1"
		},
		{
			"id": "l0_0",
			"type": "text",
			"x": 580,
			"y": -388,
			"width": 200,
			"height": 56,
			"text": "Live preview",
			"color": "1"
		},
		{
			"id": "l0_1",
			"type": "text",
			"x": 580,
			"y": -308,
			"width": 200,
			"height": 56,
			"text": "Source mode",
			"color": "1"
		},
		{
			"id": "l0_2",
			"type": "text",
			"x": 580,
			"y": -228,
			"width": 200,
			"height": 56,
			"text": "Auto-pairs",
			"color": "1"
		},
		{
			"id": "b1",
			"type": "text",
			"x": 300,
			"y": -108,
			"width": 200,
			"height": 56,
			"text": "**Search**",
			"color": "2"
		},
		{
			"id": "l1_0",
			"type": "text",
			"x": 580,
			"y": -148,
			"width": 200,
			"height": 56,
			"text": "Operators",
			"color": "2"
		},
		{
			"id": "l1_1",
			"type": "text",
			"x": 580,
			"y": -68,
			"width": 200,
			"height": 56,
			"text": "Backlinks",
			"color": "2"
		},
		{
			"id": "b2",
			"type": "text",
			"x": 300,
			"y": 92,
			"width": 200,
			"height": 56,
			"text": "**Data**",
			"color": "4"
		},
		{
			"id": "l2_0",
			"type": "text",
			"x": 580,
			"y": 12,
			"width": 200,
			"height": 56,
			"text": "Dataview",
			"color": "4"
		},
		{
			"id": "l2_1",
			"type": "text",
			"x": 580,
			"y": 92,
			"width": 200,
			"height": 56,
			"text": "Bases",
			"color": "4"
		},
		{
			"id": "l2_2",
			"type": "text",
			"x": 580,
			"y": 172,
			"width": 200,
			"height": 56,
			"text": "Start page",
			"color": "4"
		},
		{
			"id": "b3",
			"type": "text",
			"x": 300,
			"y": 292,
			"width": 200,
			"height": 56,
			"text": "**Canvas**",
			"color": "6"
		},
		{
			"id": "l3_0",
			"type": "text",
			"x": 580,
			"y": 252,
			"width": 200,
			"height": 56,
			"text": "Drawings",
			"color": "6"
		},
		{
			"id": "l3_1",
			"type": "text",
			"x": 580,
			"y": 332,
			"width": 200,
			"height": 56,
			"text": "Boards",
			"color": "6"
		}
	],
	"edges": [
		{
			"id": "eb0",
			"fromNode": "root",
			"fromSide": "right",
			"toNode": "b0",
			"toSide": "left",
			"color": "1"
		},
		{
			"id": "el0_0",
			"fromNode": "b0",
			"fromSide": "right",
			"toNode": "l0_0",
			"toSide": "left",
			"color": "1"
		},
		{
			"id": "el0_1",
			"fromNode": "b0",
			"fromSide": "right",
			"toNode": "l0_1",
			"toSide": "left",
			"color": "1"
		},
		{
			"id": "el0_2",
			"fromNode": "b0",
			"fromSide": "right",
			"toNode": "l0_2",
			"toSide": "left",
			"color": "1"
		},
		{
			"id": "eb1",
			"fromNode": "root",
			"fromSide": "right",
			"toNode": "b1",
			"toSide": "left",
			"color": "2"
		},
		{
			"id": "el1_0",
			"fromNode": "b1",
			"fromSide": "right",
			"toNode": "l1_0",
			"toSide": "left",
			"color": "2"
		},
		{
			"id": "el1_1",
			"fromNode": "b1",
			"fromSide": "right",
			"toNode": "l1_1",
			"toSide": "left",
			"color": "2"
		},
		{
			"id": "eb2",
			"fromNode": "root",
			"fromSide": "right",
			"toNode": "b2",
			"toSide": "left",
			"color": "4"
		},
		{
			"id": "el2_0",
			"fromNode": "b2",
			"fromSide": "right",
			"toNode": "l2_0",
			"toSide": "left",
			"color": "4"
		},
		{
			"id": "el2_1",
			"fromNode": "b2",
			"fromSide": "right",
			"toNode": "l2_1",
			"toSide": "left",
			"color": "4"
		},
		{
			"id": "el2_2",
			"fromNode": "b2",
			"fromSide": "right",
			"toNode": "l2_2",
			"toSide": "left",
			"color": "4"
		},
		{
			"id": "eb3",
			"fromNode": "root",
			"fromSide": "right",
			"toNode": "b3",
			"toSide": "left",
			"color": "6"
		},
		{
			"id": "el3_0",
			"fromNode": "b3",
			"fromSide": "right",
			"toNode": "l3_0",
			"toSide": "left",
			"color": "6"
		},
		{
			"id": "el3_1",
			"fromNode": "b3",
			"fromSide": "right",
			"toNode": "l3_1",
			"toSide": "left",
			"color": "6"
		}
	]
}"####,
    ),
    (
        "Canvas/Launch plan.canvas",
        r####"{
	"nodes": [
		{
			"id": "g1",
			"type": "group",
			"x": -40,
			"y": -60,
			"width": 560,
			"height": 520,
			"label": "Build",
			"color": "4"
		},
		{
			"id": "g2",
			"type": "group",
			"x": 640,
			"y": -60,
			"width": 520,
			"height": 520,
			"label": "Ship",
			"color": "2"
		},
		{
			"id": "t1",
			"type": "text",
			"x": 0,
			"y": 0,
			"width": 300,
			"height": 120,
			"text": "## Finish the canvas\nDrawings and boards open from the file tree.",
			"color": "4"
		},
		{
			"id": "f1",
			"type": "file",
			"x": 0,
			"y": 170,
			"width": 440,
			"height": 260,
			"file": "Projects/Notora roadmap.md"
		},
		{
			"id": "t2",
			"type": "text",
			"x": 680,
			"y": 0,
			"width": 300,
			"height": 120,
			"text": "## Write the docs\nReadme, screenshots, a short tour.",
			"color": "2"
		},
		{
			"id": "l1",
			"type": "link",
			"x": 680,
			"y": 190,
			"width": 340,
			"height": 110,
			"url": "https://jsoncanvas.org/spec/1.0/"
		},
		{
			"id": "f2",
			"type": "file",
			"x": 680,
			"y": 310,
			"width": 400,
			"height": 110,
			"file": "Attachments/logo.svg"
		},
		{
			"id": "t3",
			"type": "text",
			"x": 330,
			"y": 520,
			"width": 340,
			"height": 90,
			"text": "**Release 0.3.0**\nTag it, build it, scan it.",
			"color": "6"
		}
	],
	"edges": [
		{
			"id": "x1",
			"fromNode": "t1",
			"fromSide": "right",
			"toNode": "t2",
			"toSide": "left",
			"label": "then",
			"color": "5"
		},
		{
			"id": "x2",
			"fromNode": "f1",
			"fromSide": "bottom",
			"toNode": "t3",
			"toSide": "top",
			"label": "informs",
			"color": "4"
		},
		{
			"id": "x3",
			"fromNode": "f2",
			"fromSide": "bottom",
			"toNode": "t3",
			"toSide": "right",
			"label": "blocks",
			"color": "1"
		},
		{
			"id": "x4",
			"fromNode": "t2",
			"fromSide": "bottom",
			"toNode": "l1",
			"toSide": "top"
		}
	]
}"####,
    ),
    (
        "Canvas and board.md",
        r####"---
tags: [canvas]
---
# Canvas and board

A drawing, shown here as a still picture:

![[Sketch.excalidraw]]

And a board:

![[Launch plan.canvas]]
"####,
    ),
    (
        "Mermaid demo.md",
        r####"---
tags: [diagram]
---
# Mermaid demo

A flow chart, drawn from text:

```mermaid
flowchart LR
  A[Write a note] --> B{Link it?}
  B -- yes --> C[[Wiki link]]
  B -- no --> D[Keep it loose]
  C --> E[Backlinks]
  D --> E
```

And a sequence:

```mermaid
sequenceDiagram
  participant You
  participant Notora
  You->>Notora: Ctrl+O
  Notora-->>You: the note, at once
```

A diagram with a mistake shows a message instead of breaking the page:

```mermaid
flowchart LR
  A -->
```
"####,
    ),
    (
        "Daily/2026-11-24.md",
        r####"# 2026-11-24

Planned the canvas work.
"####,
    ),
    (
        "Daily/2026-11-25.md",
        r####"# 2026-11-25

Boards: groups and edges.
"####,
    ),
    (
        "Daily/2026-11-27.md",
        r####"# 2026-11-27

Fixed the tree selection.
"####,
    ),
    (
        "Daily/2026-11-28.md",
        r####"# 2026-11-28

Reviewed Dataview results.
"####,
    ),
    (
        "Weekly/2026-W48.md",
        r####"# Week 48

Shipped N3, started N4.
"####,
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
