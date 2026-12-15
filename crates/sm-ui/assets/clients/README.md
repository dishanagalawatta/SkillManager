# Client logos (QuickCopy format pills)

Pre-rendered 96×96 RGBA PNGs embedded via `include_bytes!` in
`quick_copy_model::client_logo`. White-recolored marks
(codex/cursor/opencode) sit on a black chip in the UI; the rest are
full-colour/brand-coloured on transparent.

| File | Source |
|---|---|
| `claude.png` | Simple Icons `claude` (#D97757 terracotta starburst) via Simple Icons CDN |
| `codex.png` | OpenAI symbol (Wikimedia Commons, ex ChatGPT CDN asset; Simple Icons excludes OpenAI marks), recoloured **white** |
| `cursor.png` | Simple Icons `cursor`, recoloured **white** |
| `opencode.png` | Simple Icons `opencode` (hollow square glyph), recoloured **white** |
| `gemini.png` | Simple Icons `googlegemini` (#8E75B2 purple sparkle) |
| `antigravity.png` | Official full-colour mark from antigravity.google press assets |

## Regeneration

```sh
rsvg-convert -w 96 -h 96 <svg> -o <png>
```

For the white-recoloured marks, recolour the SVG paths to `#ffffff`
before rendering. Keep renders at 96×96 RGBA with transparency.
