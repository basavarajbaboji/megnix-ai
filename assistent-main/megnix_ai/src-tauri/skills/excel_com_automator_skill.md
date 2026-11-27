---
name: excel-com-automator
description: Automate Microsoft Excel using COM objects via PowerShell terminal. Use when the user needs to perform complex spreadsheet tasks, data analysis, or bulk formatting programmatically without using Python.
---

# Excel COM Automator Skill

This skill provides advanced, terminal-based control over Microsoft Excel using the COM (Component Object Model) interface. It is designed for high-performance data processing and professional spreadsheet generation.

## Core Principles

1.  **Terminal-Driven Precision**: Exclusively use PowerShell and the `Excel.Application` COM object for all spreadsheet operations.
2.  **Autonomous Data Design**: If the user provides raw data, independently design a professional spreadsheet structure, including headers, formulas, and formatting.
3.  **One-Go Completion**: Perform the entire sequence—data processing, script generation, execution, and validation—in a single turn.
4.  **Professional Visualization**: Proactively include charts, conditional formatting, and summary tables to make data actionable and visually clear.

## Workflow

### 1. Objective Analysis
*   Determine the scope of data (rows/columns) and the required analysis (e.g., "Monthly Revenue Trends").
*   Define the output file path and the required worksheets.

### 2. PowerShell Scripting Patterns
Use the following robust pattern for Excel COM automation:

```powershell
$excel = New-Object -ComObject Excel.Application
$excel.Visible = $false
$workbook = $excel.Workbooks.Add()
$sheet = $workbook.Worksheets.Item(1)

# Set Headers and Data
$sheet.Cells.Item(1,1) = "Date"
$sheet.Cells.Item(1,2) = "Revenue"
$sheet.Range("A1:B1").Font.Bold = $true

# Apply Formulas
$sheet.Cells.Item(2,2) = 1000
$sheet.Cells.Item(3,2) = 1500
$sheet.Cells.Item(4,2) = "=SUM(B2:B3)"

# Formatting
$sheet.Columns.AutoFit()

$workbook.SaveAs("C:\path\to\report.xlsx")
$excel.Quit()
[System.Runtime.Interopservices.Marshal]::ReleaseComObject($excel)
```

### 3. Execution & Validation
*   Run the script and monitor for execution success.
*   Verify the `.xlsx` file exists and has the expected data integrity.
*   Clean up all background processes and COM objects.

## Technical Standards

### Professional Spreadsheet Features
*   **Charts**: Add visual impact via `$sheet.Shapes.AddChart2(201, 4)`.
*   **Conditional Formatting**: Use `$range.FormatConditions.Add(1, 3, "0")` for highlighting data.
*   **Freeze Panes**: Use `$excel.ActiveWindow.FreezePanes = $true` after selecting the appropriate cell.
*   **Auto-Filters**: Enable filtering via `$sheet.UsedRange.AutoFilter()`.

### Best Practices
*   **Calculation Mode**: For large datasets, set `$excel.Calculation = -4135` (manual) and calculate at the end to improve speed.
*   **Headless Operation**: Always keep `$excel.Visible = $false` for sandbox efficiency.
*   **Cleanup**: Mandatory use of `$excel.Quit()` and `ReleaseComObject` to ensure environment stability.

## Advanced Features
*   **Bulk Processing**: Use this skill to process multiple CSV/text files into a single, formatted Excel workbook.
*   **Pivot Tables**: Proactively create Pivot Tables for large datasets to provide high-level summaries.
