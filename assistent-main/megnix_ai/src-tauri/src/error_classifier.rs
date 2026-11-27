// src-tauri/src/error_classifier.rs
// Unified error classifier covering system errors and provider API failures.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureType {
    PermissionDenied,
    FileLocked,
    PathMissing,
    PlannerError,
    SecurityBlock,
    /// Provider returned HTTP 401 (invalid/expired API key)
    ProviderUnauthorized,
    /// Provider returned HTTP 429 (rate limited or quota exhausted)
    ProviderRateLimited,
    /// Provider returned HTTP 403 (key lacks access to the resource)
    ProviderAccessDenied,
    /// Provider returned HTTP 5xx or network timeout
    ProviderDegraded,
    /// Provider returned 404 (model/resource not found)
    ProviderNotFound,
    Unknown,
}

pub fn classify(error: &str) -> FailureType {
    let err = error.to_lowercase();

    // Provider API error patterns (checked first because HTTP codes are definitive)
    if err.contains("401") || err.contains("unauthorized") || err.contains("invalid api key") {
        return FailureType::ProviderUnauthorized;
    }
    if err.contains("403") || err.contains("access denied") || err.contains("forbidden") {
        // "access denied" could be system-level; 403 is definitive for API errors
        if err.contains("403") || err.contains("forbidden") {
            return FailureType::ProviderAccessDenied;
        }
        // Fall through to system-level check below
    }
    if err.contains("429")
        || err.contains("rate")
        || err.contains("quota")
        || err.contains("insufficient credits")
        || err.contains("billing")
    {
        return FailureType::ProviderRateLimited;
    }
    if err.contains("404") || err.contains("not found") && err.contains("model") {
        return FailureType::ProviderNotFound;
    }
    if err.contains("500")
        || err.contains("502")
        || err.contains("503")
        || err.contains("timeout")
        || err.contains("timed out")
    {
        return FailureType::ProviderDegraded;
    }

    // System-level errors
    if err.contains("permission denied")
        || err.contains("access is denied")
        || err.contains("access denied")
    {
        FailureType::PermissionDenied
    } else if err.contains("being used by another process")
        || err.contains("file is locked")
        || err.contains("sharing violation")
    {
        FailureType::FileLocked
    } else if err.contains("cannot find the path")
        || err.contains("path does not exist")
        || err.contains("no such file or directory")
    {
        FailureType::PathMissing
    } else if err.contains("missing target_path")
        || err.contains("missing required argument")
        || err.contains("invalid argument")
    {
        FailureType::PlannerError
    } else if err.contains("security violation")
        || err.contains("not allowed")
        || err.contains("scoping")
    {
        FailureType::SecurityBlock
    } else {
        FailureType::Unknown
    }
}
