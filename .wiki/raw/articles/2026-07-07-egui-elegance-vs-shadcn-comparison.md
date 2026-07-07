---
title: "egui-elegance vs egui-shadcn: Component Library Comparison for ehash-forge"
source: https://github.com/stephenberry/egui-elegance
type: article
tags: [egui, egui-elegance, egui-shadcn, comparison, component-library, ehash-forge]
summary: "Detailed comparison of egui-elegance (50+ widgets, 4 paired themes, Palette struct) vs egui-shadcn (60+ components, shadcn/ui port, egui_flex flexbox) for ehash-forge's specific needs: balance display, keyset tables, melt modals, tab navigation, alert banners, status indicators."
quality: 4
retrieved: 2026-07-07
---

# egui-elegance vs egui-shadcn for ehash-forge

## Feature Comparison

| Feature | egui-elegance | egui-shadcn |
|---------|--------------|-------------|
| Components | 50+ | 60+ |
| Built-in themes | 4 (Slate, Charcoal, Frost, Paper) | 2 (Light, Dark) |
| Layout system | Cards, Modals, Drawers | egui_flex (flexbox) |
| Theme architecture | Palette + Typography + Shape params | ShadcnTheme struct |
| Icons | Bundled symbols font (15KB) | 1600+ Lucide SVG icons |
| Installation | `Theme::slate().install(ctx)` | `setup_fonts()` + `set_shadcn_theme()` |
| WASM size | Unknown (likely smaller) | ~3.6MB |
| Dependencies | egui only | egui + egui_flex |
| Design language | Custom (material-inspired) | shadcn/ui (web port) |
| Dark/light pairing | Yes (layout-stable) | Yes |

## ehash-forge Widget Needs → Library Mapping

### Balance Display (Wallet Tab)

| Need | egui-elegance | egui-shadcn |
|------|--------------|-------------|
| Large balance number | StatCard (value + label + sparkline) | Card + custom typography |
| Keyset breakdown | Card + inner Grid | Card + Table |
| Expiry progress | ProgressRing (gauge zones) | Progress bar |
| Tier badges | Badge / StatusPill | Badge |

**Winner**: egui-elegance — StatCard and ProgressRing are purpose-built for KPI display and gauge visualization.

### Tab Navigation (Top Bar)

| Need | egui-elegance | egui-shadcn |
|------|--------------|-------------|
| 9 tabs | TabBar (focus-accent underlines) | Tabs component |
| Grouped tabs | SegmentedControl | — |
| Settings gear | TabBar supports icons | — |

**Winner**: egui-elegance — TabBar with underlines looks more polished than selectable_value.

### Melt Confirmation (Modal)

| Need | egui-elegance | egui-shadcn |
|------|--------------|-------------|
| Modal dialog | Modal (dedicated overlay) | Dialog / AlertDialog |
| Details grid | Built-in Grid support | PropertyGrid |
| Confirm/Cancel | Button (accent colors) | Button with variants |

**Winner**: Tie — both have proper modal support vs current egui::Window hack.

### Alert Banner (Melting Deadlines)

| Need | egui-elegance | egui-shadcn |
|------|--------------|-------------|
| Warning banner | Toast / Alert pattern | Alert component |
| Urgency colors | palette.danger / palette.warning | Built-in alert variants |
| Action button | Button in toast | Button in alert |

**Winner**: egui-shadcn — Alert component with built-in icon + description + action is more semantic.

### Quote Table (Mint Tab)

| Need | egui-elegance | egui-shadcn |
|------|--------------|-------------|
| Striped table | Card + Grid | Table component |
| Filter dropdown | Select widget | Combobox / Select |
| Status labels | StatusPill (colored) | Badge |

**Winner**: egui-shadcn — Table component with built-in sorting/pagination is more complete.

### Busy Overlay (Spinner)

| Need | egui-elegance | egui-shadcn |
|------|--------------|-------------|
| Full-screen overlay | Modal (semi-transparent bg) | Dialog |
| Spinner | Spinner widget | Spinner / Skeleton |
| Status text | Built-in label | Built-in |

**Winner**: Tie.

### Connection Status (Dot Indicator)

| Need | egui-elegance | egui-shadcn |
|------|--------------|-------------|
| Colored dot | Indicator widget | Badge with dot |
| Tooltip | Built-in tooltip support | Tooltip component |

**Winner**: egui-elegance — Indicator widget is purpose-built for this.

## Recommendation for ehash-forge

**Start with catppuccin-egui or egui-aesthetix** for immediate theme improvement (zero widget changes required — just colors and spacing). Then consider:

### If adopting a component library:

**egui-elegance is the better fit** because:

1. **StatCard** directly maps to ehash balance/keyset display needs
2. **ProgressRing** with gauge zones fits keyset expiry visualization
3. **Paired themes** (dark/light) with zero layout shift is cleaner
4. **Palette struct** with focus ring + 6 accent pairs matches ehash's semantic needs (tiers = colors)
5. **Lighter** — no flexbox dep, smaller WASM if web export is ever needed
6. **Three usage patterns** (leaf via `ui.add()`, containers via `.show()`, overlays at Context) match ehash-forge's existing architecture

**egui-shadcn would be better if**:
- ehash-forge needed a matching web dashboard (same design language)
- Flexbox layout was critical (responsive card grids)
- 1600+ icons were needed (ehash-forge currently uses none)
- Table with sorting/pagination was critical

### Incremental Adoption Strategy

1. **Week 1**: catppuccin-egui + palette expansion in theme.rs (10 lines changed)
2. **Week 2**: Card frames around existing content sections (wrap Grid/content in Frame)
3. **Week 3**: Replace tab bar with egui-elegance TabBar or SegmentedControl
4. **Week 4**: Replace melt confirmation egui::Window with Modal
5. **Week 5**: Replace balance display with StatCard + ProgressRing
6. **Future**: Replace alert banner with Toast system, add Drawer for settings

Each step is independently shippable and backwards-compatible.
