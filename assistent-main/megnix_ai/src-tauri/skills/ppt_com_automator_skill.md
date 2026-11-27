---
name: ppt-com-automator
description: Automate Microsoft PowerPoint using COM objects via PowerShell terminal. Use when the user needs to create, edit, or generate slide decks programmatically without using Python.
---

# PPT COM Automator Skill

This skill enables deep, terminal-based automation of Microsoft PowerPoint. It focuses on programmatically creating visually impactful presentations, managing slide layouts, and inserting content with high precision.

## Core Principles

1.  **Terminal-First Presentation**: Use PowerShell and the `PowerPoint.Application` COM object for all slide-related tasks.
2.  **Autonomous Slide Design**: If slide content is not provided, research the topic and design a logical, engaging presentation structure independently.
3.  **One-Go Generation**: Complete the entire presentation—from research and layout design to final file saving—in a single turn.
4.  **Visual Impact**: Prioritize professional layouts, consistent themes, and high-quality visual elements (tables, charts, images) by default.

## Workflow

### 1. Presentation Structuring
*   Define the objective (e.g., "Quarterly Business Review").
*   Plan the slide sequence: Title Slide → Agenda → Content Slides (with charts/tables) → Summary → Q&A.

### 2. PowerShell Scripting Patterns
Use the following robust pattern for PowerPoint automation:

```powershell
$ppt = New-Object -ComObject PowerPoint.Application
$ppt.Visible = [Microsoft.Office.Core.MsoTriState]::msoTrue # Required for some PPT operations
$presentation = $ppt.Presentations.Add()

# Add a Title Slide (Layout 1)
$slide1 = $presentation.Slides.Add(1, 1) 
$slide1.Shapes.Title.TextFrame.TextRange.Text = "Professional Presentation"
$slide1.Shapes.Item(2).TextFrame.TextRange.Text = "Generated via COM Automation"

# Add a Content Slide (Layout 2)
$slide2 = $presentation.Slides.Add(2, 2)
$slide2.Shapes.Title.TextFrame.TextRange.Text = "Key Findings"
$slide2.Shapes.Item(2).TextFrame.TextRange.Text = "Finding 1`nFinding 2`nFinding 3"

$presentation.SaveAs("C:\path\to\presentation.pptx")
$ppt.Quit()
[System.Runtime.Interopservices.Marshal]::ReleaseComObject($ppt)
```

### 3. Execution & Delivery
*   Run the script and monitor for errors.
*   Verify the `.pptx` file is generated and contains the expected number of slides.
*   Clean up COM objects to ensure environment stability.

## Technical Standards

### Professional Slide Design
*   **Layouts**: Use standard layouts (Title, Title and Content, Two Content) for consistency.
*   **Themes**: Apply built-in themes via `$presentation.ApplyTemplate("path/to/template.potx")` if available.
*   **Visuals**: 
    *   **Tables**: Insert via `$slide.Shapes.AddTable($rows, $cols, $left, $top, $width, $height)`.
    *   **Images**: Insert via `$slide.Shapes.AddPicture($path, $false, $true, $left, $top, $width, $height)`.

### Best Practices
*   **Text Formatting**: Use clear, readable fonts and appropriate font sizes (min 24pt for body).
*   **Cleanup**: Always use `$ppt.Quit()` to close the background process.
*   **Error Handling**: Use `try/finally` blocks to ensure the application closes even if a slide fails to render.

## Advanced Features
*   **Bulk Generation**: Proactively use this skill for generating multi-slide decks from research data.
*   **PDF Export**: Offer to export the presentation to PDF using `$presentation.ExportAsFixedFormat($path, 2)`.
