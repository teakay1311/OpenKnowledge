#!/usr/bin/env python3
"""Generate a side-by-side HTML visual comparison report against Reference Pack V3.0."""

import html
import json
import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PACK = ROOT.parent / "Knowledge_UI_Reference_Pack_V3.0"
OUT = ROOT / ".visual-output"
CAPTURED = OUT / "captured.json"
REPORT = OUT / "report.html"


def main() -> None:
    if not CAPTURED.exists():
        raise SystemExit(f"Missing {CAPTURED}. Run pnpm test:visual first.")

    items = json.loads(CAPTURED.read_text(encoding="utf-8"))
    overflow_items = [x for x in items if x.get("overflowX")]

    rows = []
    for item in items:
        ref_rel = os.path.relpath(PACK / item["refPng"], OUT)
        act_rel = item["actualPng"]
        badge = (
            '<span class="badge warn">Overflow X</span>'
            if item.get("overflowX")
            else '<span class="badge ok">OK</span>'
        )
        rows.append(
            f"""
            <article class="card" data-theme="{html.escape(item['theme'])}" data-id="{html.escape(item['id'])}">
              <header>
                <strong>{html.escape(item['id'])} · {html.escape(item['state'])} ({html.escape(item['theme'])})</strong>
                <span>{item['width']}×{item['height']} · {html.escape(item['title'])}</span>
                {badge}
              </header>
              <div class="pair">
                <figure><figcaption>Reference V3.0</figcaption><img loading="lazy" src="{html.escape(ref_rel)}" alt="ref" /></figure>
                <figure><figcaption>Built UI</figcaption><img loading="lazy" src="{html.escape(act_rel)}" alt="built" /></figure>
              </div>
            </article>
            """
        )

    doc = f"""<!doctype html>
<html lang="vi">
<head>
  <meta charset="utf-8" />
  <title>Knowledge Visual Comparison Report ({len(items)} screens)</title>
  <style>
    body {{ font-family: -apple-system, BlinkMacSystemFont, sans-serif; margin: 20px; background: #f6f4ef; color: #1c1917; }}
    .meta {{ margin-bottom: 18px; padding: 12px 16px; background: #fff; border: 1px solid #e6e1d8; border-radius: 10px; }}
    .card {{ background: #fff; border: 1px solid #e6e1d8; border-radius: 12px; padding: 14px; margin-bottom: 18px; }}
    .card header {{ display: flex; justify-content: space-between; align-items: center; gap: 12px; margin-bottom: 10px; font-size: 13px; }}
    .pair {{ display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }}
    figure {{ margin: 0; background: #faf9f5; padding: 8px; border-radius: 8px; border: 1px solid #ece7df; }}
    figcaption {{ font-size: 11px; color: #6e6a64; margin-bottom: 6px; }}
    img {{ max-width: 100%; height: auto; display: block; border: 1px solid #e6e1d8; }}
    .badge {{ padding: 2px 8px; border-radius: 999px; font-size: 11px; font-weight: 600; }}
    .badge.ok {{ background: #eaf4ee; color: #2d6a4f; }}
    .badge.warn {{ background: #fdecec; color: #b42318; }}
  </style>
</head>
<body>
  <div class="meta">
    <h1>Knowledge Visual Comparison Report</h1>
    <p>Total unique states captured: <strong>{len(items)}</strong> · Horizontal overflow count: <strong>{len(overflow_items)}</strong></p>
  </div>
  {"".join(rows)}
</body>
</html>
"""
    REPORT.write_text(doc, encoding="utf-8")
    print(f"Wrote {REPORT} ({len(items)} screens, {len(overflow_items)} horizontal overflows)")


if __name__ == "__main__":
    main()
