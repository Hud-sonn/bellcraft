# BellCraft feature audit

What the requested tools map to in this fork, and what is still missing. Checked against the code
on 2026-12-28 (`crates/engine`, `crates/ui-egui`, `crates/mcp`, `crates/agent`).

| Requested | Status | Where |
| --- | --- | --- |
| AI agent | Present (desktop) | Agent tab (`crates/ui-egui/src/chat.rs`, `crates/agent`): tool calling over the in-app MCP server, images in requests. **Added in this fork:** the **Terminal** tab (`crates/ui-egui/src/terminal_panel.rs`, `crates/agent/src/terminal.rs`) runs the person's shell, Claude Code, Codex, OpenCode or Antigravity in an embedded PTY; Claude Code gets BellCraft's MCP server through `--mcp-config` when the agent link is on, and every program gets `BELLCRAFT_CLI`/`BELLCRAFT_FILE`. |
| Assets | Present | Assets panel (`crates/ui-egui/src/panels/assets_panel.rs`) with built-in icon sets, libraries and team libraries. |
| Cut out (remove background) | Present (local, added in this fork) | `image.cutout` (context menu **Remove background**): flood-fills the border-touching background of an image fill to transparency (adjustable `tolerance`) and stores the result as a new PNG, keeping the fill's mode, crop and adjustments. Does not use a model. |
| Pen tools | Present | Canvas pencil/pen tools and path editing (`crates/engine/src/tools`, `crates/ui-egui/src/canvas`). |
| Erase | Present | Pencil/board eraser modes on the canvas. |
| Adding pictures | Present | Image fills: place, replace, crop, adjust, presets, edit in PhotoCraft (`image.replace`, `image.adjust`, `image.crop*`, `image.editInPhotoCraft`, `image.syncEdits`). |
| Comment tools | Present | Comments, board vote and timer commands (`comment.add`, `comment.prompt`, `board.vote`, `board.timer`), comment popups and "Copy for AI". |
| Sticky notes | Present | Sticky notes/boards (`crates/engine` board + `crates/ui-egui` sticky UI). |
| MCP connection | Present | MCP server (`crates/mcp`) over loopback HTTP and `bellcraft-cli mcp` stdio, plus the control server's agent link (`crates/ui-egui/src/agents.rs`). The Terminal panel uses the same MCP server. |
| Motion | Present | Motion timeline, keyframes, preview and export (`crates/ui-egui/src/motion`, `motion.*` commands). |
| AI image tools (upscale, erase object, expand, generate) | **Missing** | Listed in `docs/gaps.md` §19. Needs a connected image model; cut out is covered locally by `image.cutout`. |
| First draft from a prompt | **Missing** | `docs/gaps.md` §19. |
| Rename layers from content | **Missing** | `docs/gaps.md` §19. |
| Add interactions (one-click prototype flows) | **Missing** | `docs/gaps.md` §19 (found 2026-12-10). |
| Visual search by sketch or image | **Missing** | `docs/gaps.md` §19. |
| Plugins/shaders generated from a description | **Missing** | `docs/gaps.md` §19. |
