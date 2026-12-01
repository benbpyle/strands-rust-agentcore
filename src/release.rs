use serde::Serialize;
use strands::{ToolError, tool};

#[derive(Serialize)]
pub(super) struct Release {
    id: &'static str,
    service: &'static str,
    planned_hour_utc: u8,
    summary: &'static str,
}

#[derive(Serialize)]
pub(super) struct ChangeWindow {
    start_hour_utc: u8,
    end_hour_utc_exclusive: u8,
    inside_window: bool,
}

#[tool(description = "Look up the service, planned UTC hour, and summary for a release ID.")]
pub(super) async fn get_release(
    /// Release ID, such as REL-1042.
    release_id: String,
) -> Result<Option<Release>, ToolError> {
    Ok(match release_id.trim().to_ascii_uppercase().as_str() {
        "REL-1042" => Some(Release {
            id: "REL-1042",
            service: "billing-api",
            planned_hour_utc: 16,
            summary: "Add retry handling for invoice generation.",
        }),
        "REL-1043" => Some(Release {
            id: "REL-1043",
            service: "catalog-api",
            planned_hour_utc: 19,
            summary: "Update product search indexing.",
        }),
        _ => None,
    })
}

#[tool(description = "Check whether a service's planned UTC hour falls inside its change window.")]
pub(super) async fn get_change_window(
    /// Canonical service name returned by get_release.
    service: String,
    /// The planned hour from get_release, from 0 through 23 UTC.
    planned_hour_utc: u8,
) -> Result<Option<ChangeWindow>, ToolError> {
    if planned_hour_utc > 23 {
        return Err(ToolError::msg("planned_hour_utc must be between 0 and 23"));
    }

    let (start, end) = match service.as_str() {
        "billing-api" => (14, 18),
        "catalog-api" => (12, 17),
        _ => return Ok(None),
    };
    Ok(Some(ChangeWindow {
        start_hour_utc: start,
        end_hour_utc_exclusive: end,
        inside_window: (start..end).contains(&planned_hour_utc),
    }))
}
