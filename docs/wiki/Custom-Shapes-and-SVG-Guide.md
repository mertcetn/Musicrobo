# Custom Shapes and SVG Guide

Musicrobo renders spectrum bars around **Radial Circle**, **Linear Wave**, **Star**, **Heart**, **Hexagon**, or any custom **Bezier Spline** / **`.svg` document** created in **Musicrobo Studio -> Visualizer & Shapes**.

---

## 1. Custom Bezier vs. Full `.svg` Import

- **Interactive Spline Canvas:** Drag control points to build continuous closed (`Petal Loop`) or open (`Wave Spline`) anchor curves normalized into `[-1, 1]` local space.
- **`.svg` Code / File Import:** Paste raw `<svg>...</svg>` markup or `.svg` file content (including `<circle>`, `<ellipse>`, `<rect>`, `<path>`, `<g transform="...">`, multi-subpath icons like logos, and stroked shapes). `usvg` resolves transforms, flattens curves, preserves multi-subpath disconnects without spurious jump lines, and extracts stroke/fill colors.

---

## 2. Flexible Bar & SVG Controls

Available in **Musicrobo Studio -> Visualizer & Shapes -> Flexible Bar & SVG Styling**:

| Control | Range / Options | Effect |
| --- | --- | --- |
| **Bar Count** | `16 .. 128` | Number of FFT spectrum bars distributed along the contour. |
| **Bar Width** | `0.3 .. 3.0` | Base thickness multiplier for bars. |
| **Bar Spacing** | `0.4 .. 2.5` | Tightens (`> 1.0` narrows bars to increase gap) or widens (`< 1.0`) visual spacing. |
| **Bar Shape** | `Capsule`, `Sharp`, `Dots`, `Needle`, `Ribbon` | Base SDF bar geometry (overridable per bar via Style Script `shape`). |
| **Growth Direction** | `Outward`, `Inward`, `Mirror` | Radial normal direction (`Linear Wave` defaults to `Mirror`). |
| **Contour Thickness** | `0.25 .. 4.0` | Thickness multiplier for the SVG/shape outline frame itself. |
| **Shape Rotation** | `-180° .. +180°` | Rotates the entire SVG shape and bar normals before rendering. |
| **Bass Pulse Strength** | `0.0 .. 3.0` | Scales whole-shape radial breathing with track `rms` loudness. |
| **SVG Aspect Mode** | `Fit (Preserve Aspect)` \| `Stretch to Widget` | Preserves original SVG proportions or stretches into the widget bounds. |
| **Preserve Original SVG Colors** | Toggle (`true` / `false`) | Keeps the `<svg>` file's original stroke/fill colors on contour segments instead of tinting with the album/custom palette. |
| **Contour Segment Budget** | `32 .. 256` | Maximum number of flattened contour polyline segments sent to the GPU (`shape.wgsl`). |

---

## 3. SVG GPU Impact Analyzer

Because complex `.svg` illustrations can contain thousands of Bezier curves and subpaths, Studio runs `analyze_svg_gpu_impact` (`musicrobo-core/src/svg_analyze.rs`) before rendering:

- **Safe** (`estimated_instances <= 192` and raw subpaths `<= 16`): Smooth low-GPU cost.
- **Moderate** (`estimated_instances <= 320` or raw subpaths `<= 32`): Noticeable fragment/vertex load; shows a warning banner with `subpath_count`, `segment_count`, and estimated GPU instances.
- **Heavy** (`estimated_instances > 320` or `raw_segments > 600` or `subpaths > 32`): High GPU overhead warning. Click **Apply Safe GPU Budget** directly in the banner to clamp `bar_count` and `max_contours` down to recommended low-GPU targets automatically.
