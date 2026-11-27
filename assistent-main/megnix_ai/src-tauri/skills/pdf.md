---
name: pdf-generator
description: Create high-quality, professional PDF documents (reports, research papers, proposals, guides) by generating rich HTML/CSS/JS and converting them via a browser engine. Use when the user needs a polished document deliverable rather than plain text.
---

# PDF Generator Skill

Use this skill to transform information into professional, visually rich PDF documents. This workflow bypasses plain-text limitations by using HTML as a layout engine and Chromium for high-fidelity PDF rendering.

## Core Principles

1.  **Rich Visuals by Default**: Always include professional layouts, tables, charts, and diagrams. Never deliver a plain text PDF unless explicitly requested.
2.  **Autonomous Content Creation**: If the user provides a topic but no content, research and generate the full report content independently. Do not ask for content if you can find or create it.
3.  **One-Go Completion**: Complete the entire process—research, design, and conversion—in a single execution loop. Do not stop midway for confirmations.
4.  **Browser-Grade Rendering**: Use Chromium's headless print-to-pdf capability for the best results, ensuring CSS styles (including `@media print`) are respected.

## Workflow

### 1. Information Gathering & Synthesis
*   Research the topic thoroughly using available tools.
*   Structure the content into a logical flow: Cover Page → Table of Contents → Executive Summary → Main Body → Visualizations → References.

### 2. Rich HTML Design
*   **Layout**: Use modern CSS (Flexbox/Grid) for professional alignment.
*   **Components**: Embed the following where relevant:
    *   **Tables**: For data comparison and structured info.
    *   **Charts/Graphs**: Use SVG or lightweight JS libraries (e.g., Chart.js via CDN) if the environment allows, or pre-render images.
    *   **Diagrams**: Use Mermaid.js or SVG for flowcharts and architectures.
    *   **Styling**: Use professional fonts, consistent color schemes, and proper margins.
*   **Print Optimization**: Use `@media print` CSS to handle page breaks (`page-break-before: always`) and hide unnecessary web elements.

### 3. PDF Conversion

#### Option A: Python Script (Fastest, Highly Reliable)
Write a Python script using `reportlab` (installed natively on system) via `file_system_op: write`:
```python
from reportlab.lib.pagesizes import letter
from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, Table, TableStyle
from reportlab.lib.styles import getSampleStyleSheet, ParagraphStyle
from reportlab.lib import colors

doc = SimpleDocTemplate("final_report.pdf", pagesize=letter)
styles = getSampleStyleSheet()
story = [
    Paragraph("Megnix AI Report", styles['Title']),
    Spacer(1, 12),
    Paragraph("Executive Summary...", styles['Normal']),
]
doc.build(story)
```
Run via `terminal_op: execute`: `python generate_pdf.py`

#### Option B: Chromium Headless HTML-to-PDF
Save the content as `report.html` and convert via `terminal_op: execute`:
```bash
chrome --headless --disable-gpu --no-sandbox --print-to-pdf="final_report.pdf" "report.html"
```

### 4. Validation & Delivery
*   Verify `final_report.pdf` exists and has a non-zero file size (> 1 KB).
*   Confirm the file is a genuine binary PDF (starts with `%PDF-` magic bytes; NEVER raw text or markdown).
*   Deliver the verified PDF file directly to the user.

## Technical Tips

*   **Self-Contained**: Prefer embedding CSS and small assets directly in the HTML to avoid path issues during conversion.
*   **External Assets**: Ensure all external images or libraries have absolute URLs or are downloaded locally before conversion.
*   **Page Numbers**: Use CSS counters for page numbering in the footer if possible.
*   **Charts**: For the most reliable results, generate charts as images using Python/Matplotlib and embed them as local files in the HTML.
