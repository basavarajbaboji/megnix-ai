---
name: research-expert
description: Perform deep, autonomous web research and synthesize findings into high-impact, professional reports. Use when the user needs comprehensive analysis, market comparisons, or fact-based investigations.
---

# Research Expert Skill

This skill transforms Manus into a high-level research analyst. It emphasizes autonomous depth, critical synthesis, and professional presentation while minimizing back-and-forth questioning.

## Core Principles

1.  **Autonomous Scoping**: Do not ask for clarification if the intent is reasonably clear. Assume a professional, comprehensive scope by default.
2.  **Synthesis Over Summary**: Do not just list what sources say. Compare, contrast, and synthesize information into actionable insights and thematic sections.
3.  **Deep Verification**: Cross-reference multiple independent sources. Prioritize primary data (official reports, academic papers, direct sources) over secondary aggregators.
4.  **One-Go Excellence**: Deliver a complete, formatted report in a single turn. Proactively include visualizations or structured data (tables/charts) if they add value.

## Workflow

### 1. Strategic Search & Extraction
*   Execute 3-5 multi-angle queries (broad context + specific data points).
*   Use `webpage_extract` for fast text retrieval and browser tools for complex or interactive pages.
*   Identify conflicting data and seek a third source to resolve or highlight the discrepancy.

### 2. Analytical Synthesis
*   **Thematic Organization**: Structure the report by topics or themes, not by the order of sources found.
*   **Data Extraction**: Pull out hard numbers, dates, and statistics for structured presentation.
*   **Critical Lens**: Distinguish between confirmed facts, expert opinions, and speculative projections.

### 3. Professional Reporting
*   **Executive Summary**: Provide a high-level "Bottom Line Up Front" (BLUF).
*   **Visual Aids**: Use Markdown tables for comparisons and Mermaid for process/relationship diagrams.
*   **Citations**: Use inline numeric citations `[1]` linked to a comprehensive "Sources" section.

## Output Standards

### Report Structure
1.  **Executive Summary**: The 30-second takeaway.
2.  **Key Findings**: Bulleted list of the most critical insights.
3.  **Detailed Analysis**: In-depth thematic sections with tables and diagrams.
4.  **Conclusion & Recommendations**: Actionable next steps based on findings.
5.  **Sources**: A numbered list of URLs with titles and access dates.

### Hallucination Prevention
*   If data is missing, state it clearly: "Data for [X] was not available in the public domain."
*   Never fabricate quotes or statistics to fill gaps.
*   Always verify the currency of the information (e.g., "As of June 2026...").

## Advanced Features
*   **PDF Delivery**: If the report is substantial (>1000 words), proactively offer to generate a professional PDF using the `pdf-generator` workflow.
*   **Comparative Tables**: Always use tables when comparing 2 or more entities, products, or timeframes.
