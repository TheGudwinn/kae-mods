# Third-party notices

This project is licensed under the GNU General Public License v3.0 (see [LICENSE](LICENSE)). The following
bodies of third-party source are copied into this repository.

## Deadlock Mod Manager

- **Upstream:** [deadlock-mod-manager/deadlock-mod-manager](https://github.com/deadlock-mod-manager/deadlock-mod-manager),
  created by [Stormix](https://github.com/Stormix) and its contributors
- **License:** GNU General Public License v3.0

| In this repository | From | Changes, with dates |
|---|---|---|
| [src-tauri/source2-model/](src-tauri/source2-model/) | `packages/source2-model` | Copied 2026-11-20. 2026-11-21 and 2026-11-22: preview additions in `lib.rs`, `material_preview` and `vmesh`. 2026-12-24: texture writing added (`vtex_write.rs`, `vtex.rs`) |
| [src-tauri/assets/hero-model-bindings.json](src-tauri/assets/hero-model-bindings.json) | `apps/desktop/src-tauri/assets` | Copied 2026-11-20, unchanged |
| [src-tauri/data/perf_presets.json](src-tauri/data/perf_presets.json) | Performance preset catalog 2026.11.15-1 | Added 2026-11-19. The community configs are GPL-3.0 and belong to their authors, named in the file: Sqooky, Eskay, Kaizuchaneru, dacooderr. Only their `ConVars` are applied |
| Hero animation code in [src-tauri/src/commands/hero.rs](src-tauri/src/commands/hero.rs) | `foundry/animation.rs` | Added from 2026-11-20 and adapted to this app's commands, changed up to 2026-12-24 |
| Body group switching in [src/features/skins/HeroViewer.tsx](src/features/skins/HeroViewer.tsx) | `viewer-mesh-groups.ts` | Adapted from 2026-11-20 into this viewer, changed up to 2026-12-24 |
| [src/features/skins/render/](src/features/skins/render/) | `lib/animated-materials.ts`, `lib/material-shader-hooks.ts`, `components/foundry/npr-outline.ts` | Added 2026-11-22: validation with `zod` replaced by plain checks, imports adjusted. Changed up to 2026-12-24 |
| Lighting, tone mapping and post-processing in [HeroViewer.tsx](src/features/skins/HeroViewer.tsx) | `viewer-scene.ts`, `viewer-postfx.ts` | 2026-11-22: values carried into this viewer |

## ValveResourceFormat

- **Upstream:** [ValveResourceFormat](https://github.com/ValveResourceFormat/ValveResourceFormat), MIT License
- **Scope:** decoding and export behaviour in [src-tauri/source2-model/](src-tauri/source2-model/), see
  [LICENSE-ValveResourceFormat](src-tauri/source2-model/LICENSE-ValveResourceFormat)
