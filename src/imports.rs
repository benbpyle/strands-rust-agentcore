use serde::Serialize;
use strands::{ToolError, tool};

#[derive(Serialize)]
pub(super) struct ImportStatus {
    job_id: &'static str,
    state: &'static str,
    last_completed_stage: &'static str,
}

#[derive(Serialize)]
struct ImportEvent {
    stage: &'static str,
    outcome: &'static str,
    detail: &'static str,
}

#[derive(Serialize)]
pub(super) struct ImportLogs {
    job_id: &'static str,
    events: &'static [ImportEvent],
}

struct ImportJob {
    status: ImportStatus,
    events: &'static [ImportEvent],
}

static SAMPLE_JOBS: &[ImportJob] = &[
    ImportJob {
        status: ImportStatus {
            job_id: "IMP-1042",
            state: "failed",
            last_completed_stage: "text_extraction",
        },
        events: &[
            ImportEvent {
                stage: "pdf_download",
                outcome: "completed",
                detail: "Downloaded the example syllabus PDF.",
            },
            ImportEvent {
                stage: "text_extraction",
                outcome: "completed",
                detail: "Extracted text from 4 pages.",
            },
            ImportEvent {
                stage: "course_draft",
                outcome: "failed",
                detail: "Bedrock request timed out before a draft was returned.",
            },
        ],
    },
    ImportJob {
        status: ImportStatus {
            job_id: "IMP-1043",
            state: "ready_for_review",
            last_completed_stage: "course_draft",
        },
        events: &[
            ImportEvent {
                stage: "text_extraction",
                outcome: "completed",
                detail: "Extracted text from 2 pages.",
            },
            ImportEvent {
                stage: "course_draft",
                outcome: "completed",
                detail: "Saved the course draft for review.",
            },
        ],
    },
];

fn find_job(job_id: &str) -> Option<&'static ImportJob> {
    SAMPLE_JOBS
        .iter()
        .find(|job| job.status.job_id.eq_ignore_ascii_case(job_id.trim()))
}

#[tool(description = "Look up a syllabus import job's current status and last completed stage.")]
pub(super) async fn get_import_status(
    /// Import job ID, such as IMP-1042.
    job_id: String,
) -> Result<Option<&'static ImportStatus>, ToolError> {
    Ok(find_job(&job_id).map(|job| &job.status))
}

#[tool(description = "Retrieve the stage events for a syllabus import job in execution order.")]
pub(super) async fn get_import_logs(
    /// Import job ID returned by get_import_status.
    job_id: String,
) -> Result<Option<ImportLogs>, ToolError> {
    Ok(find_job(&job_id).map(|job| ImportLogs {
        job_id: job.status.job_id,
        events: job.events,
    }))
}
