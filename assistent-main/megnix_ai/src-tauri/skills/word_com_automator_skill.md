---
name: docx-com-automator
description: Automate Microsoft Word (.docx) using COM objects via PowerShell terminal. Use when the user needs to create, edit, or format professional documents programmatically without using Python.
---

# Word COM Automator Skill

This skill provides advanced, terminal-based control over Microsoft Word through the COM (Component Object Model) interface. It is designed for high-fidelity document generation and professional formatting.

## Core Principles

1.  **Terminal-Driven Formatting**: Exclusively use PowerShell and the `Word.Application` COM object for all document operations.
2.  **Autonomous Document Design**: If the user provides a topic, independently design a professional document structure, including cover pages, table of contents, and styled headers.
3.  **One-Go Completion**: Perform the entire sequence—content research, script generation, execution, and validation—in a single turn.
4.  **Professional Standards**: Proactively apply consistent styles, branding, and layout features (headers/footers, page numbers) by default.

## Workflow

### 1. Document Scoping
*   Determine the type of document (e.g., "Annual Report," "Legal Proposal").
*   Define the output file path and the required sections.

### 2. PowerShell Scripting Patterns
Use the following robust pattern for Word COM automation:

```powershell
$word = New-Object -ComObject Word.Application
$word.Visible = $false
$doc = $word.Documents.Add()
$selection = $word.Selection

# Set Title and Headers
$selection.Style = "Title"
$selection.TypeText("Professional Report Title")
$selection.TypeParagraph()

$selection.Style = "Heading 1"
$selection.TypeText("Introduction")
$selection.TypeParagraph()

# Add Body Text
$selection.Style = "Normal"
$selection.TypeText("This document was generated programmatically using COM automation.")

# Save and Cleanup
$doc.SaveAs("C:\path\to\document.docx")
$word.Quit()
[System.Runtime.Interopservices.Marshal]::ReleaseComObject($word)
```

### 3. Execution & Validation
*   Run the script and monitor for success.
*   Verify the `.docx` file exists and has the expected professional layout.
*   Clean up all background processes and COM objects.

## Technical Standards

### Professional Word Features
*   **Table of Contents**: Insert via `$doc.TablesOfContents.Add($selection.Range)`.
*   **Tables**: Create structured data via `$doc.Tables.Add($selection.Range, $rows, $cols)`.
*   **Headers/Footers**: Use `$doc.Sections.Item(1).Headers.Item(1).Range.Text = "Confidential"`.
*   **Page Numbers**: Add via `$doc.Sections.Item(1).Footers.Item(1).PageNumbers.Add()`.

### Best Practices
*   **Styles-First**: Always apply built-in styles (`Heading 1`, `Heading 2`) rather than manual font changes for consistency.
*   **Headless Operation**: Always keep `$word.Visible = $false` for sandbox efficiency.
*   **Cleanup**: Mandatory use of `$word.Quit()` and `ReleaseComObject` to ensure environment stability.

## Advanced Features
*   **Template Automation**: Use this skill to fill out existing `.dotx` templates by replacing bookmarks or searching/replacing text.
*   **Bulk Conversion**: Proactively use this skill to merge multiple text files or reports into a single, formatted Word document.
