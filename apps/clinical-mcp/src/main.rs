//! `clinical-mcp`: an MCP server over stdio that lets an AI read Clinical's scan results and
//! drive the running app. Reading opens the scan database directly; showing, scanning,
//! queueing and moving go through the app's local remote, so every action passes the same
//! checks as the app's own buttons. Moving to the Trash needs the user's own approval.

mod read;

use std::error::Error;
use std::path::PathBuf;

use clinical_remote::{Command, Finding, QueueItem, Tab};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, ServiceExt as _, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;

const INSTRUCTIONS: &str = "\
Clinical scans folders (read-only) and helps free space safely. Use these tools to answer
questions about what takes space, find files, and plan a cleanup with the user.

Reading: scan_overview first, then search_files, folder_sizes, list_findings and
compare_scans. Sizes come as bytes and text; risk says how careful to be. Never suggest
moving a Protected item, and treat High risk items (documents, photos, projects) as the
user's own work.

The app: app_status says what is open. show_in_app opens a file or folder in the Space
Map with an optional note beside it; use it to point at what you are talking about, one
item at a time for a tour. show_finding_in_app and search_in_app switch the view.

Cleanup: propose items, explain why, and ask the user. queue_for_cleanup only adds items
to the app's queue (nothing moves); give exact duplicates their kept copy. Then show the
queue and ask the user plainly whether to move those items to the Trash. Call
move_queue_to_trash only after the user says yes in this conversation, and pass their own
words. Items can be restored from History. Never decide for the user.";

/// The default number of rows a list returns.
fn default_limit() -> u32 {
    50
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ScanArgs {
    /// A saved scan's id from list_scans; the newest scan when left out.
    #[serde(default)]
    scan_id: Option<i64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ListScansArgs {
    /// How many scans, newest first.
    #[serde(default = "default_limit")]
    limit: u32,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SearchArgs {
    /// Case-insensitive text anywhere in the path, such as a name or folder.
    #[serde(default)]
    query: String,
    /// One of Images, Video, Audio, Documents, Archives & disk images, Code & data, Apps, Other.
    #[serde(default)]
    file_type: Option<String>,
    /// Only files last modified more than this many days ago.
    #[serde(default)]
    older_than_days: Option<u64>,
    /// largest (default), smallest, newest, oldest or name.
    #[serde(default)]
    sort: Option<String>,
    /// Only files beneath this folder.
    #[serde(default)]
    folder: Option<PathBuf>,
    /// Only files with an exact copy elsewhere in the scan.
    #[serde(default)]
    duplicates_only: bool,
    #[serde(default = "default_limit")]
    limit: u32,
    #[serde(default)]
    offset: u64,
    #[serde(default)]
    scan_id: Option<i64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct FolderArgs {
    /// A folder inside the scan.
    path: PathBuf,
    #[serde(default)]
    scan_id: Option<i64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum FindingKind {
    /// Byte-for-byte copies, grouped.
    ExactDuplicates,
    /// Photos that look alike; not identical.
    SimilarImages,
    /// Empty files, temporary files, incomplete downloads, installers and other rules.
    CleanupCandidates,
    EmptyFolders,
}

impl FindingKind {
    fn name(&self) -> &'static str {
        match self {
            Self::ExactDuplicates => "exact_duplicates",
            Self::SimilarImages => "similar_images",
            Self::CleanupCandidates => "cleanup_candidates",
            Self::EmptyFolders => "empty_folders",
        }
    }

    fn finding(&self) -> Finding {
        match self {
            Self::ExactDuplicates => Finding::ExactDuplicates,
            Self::SimilarImages => Finding::SimilarImages,
            Self::CleanupCandidates => Finding::CleanupCandidates,
            Self::EmptyFolders => Finding::EmptyFolders,
        }
    }
}

#[derive(Deserialize, schemars::JsonSchema)]
struct FindingsArgs {
    kind: FindingKind,
    /// How many groups or items.
    #[serde(default = "default_limit")]
    limit: u32,
    #[serde(default)]
    scan_id: Option<i64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct CompareArgs {
    /// The later scan; the newest when left out.
    #[serde(default)]
    newer_scan_id: Option<i64>,
    /// The earlier scan; the previous complete scan of the same folder when left out.
    #[serde(default)]
    older_scan_id: Option<i64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ShowArgs {
    /// A file or folder inside the scan open in the app.
    path: PathBuf,
    /// A short note shown beside it in the app, such as why it matters.
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ShowFindingArgs {
    kind: FindingKind,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum AppTab {
    Space,
    CleanUp,
    History,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct AppSearchArgs {
    tab: AppTab,
    query: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct StartScanArgs {
    /// The folder to scan; scanning only reads it.
    folder: PathBuf,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct QueueEntryArgs {
    path: PathBuf,
    /// For an exact duplicate: the copy that stays.
    #[serde(default)]
    keeper: Option<PathBuf>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct QueueArgs {
    items: Vec<QueueEntryArgs>,
    /// Why these items can go, shown beside each in the app.
    reason: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct MoveArgs {
    /// The user's own words in this conversation agreeing to move the queued items.
    user_approval: String,
}

#[derive(Clone)]
struct Clinical {
    data_dir: PathBuf,
    tool_router: ToolRouter<Self>,
}

#[tool_router(router = tool_router)]
impl Clinical {
    fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            tool_router: Self::tool_router(),
        }
    }

    /// Runs a database read off the async workers and renders its answer.
    async fn read(
        &self,
        answer: impl FnOnce(&scan_store::ScanStore) -> read::Answer + Send + 'static,
    ) -> Result<String, String> {
        let data_dir = self.data_dir.clone();
        tokio::task::spawn_blocking(move || {
            let store = read::open(&data_dir)?;
            answer(&store).map(|value| pretty(&value))
        })
        .await
        .map_err(|error| error.to_string())?
    }

    /// Sends a command to the running app and renders its reply.
    async fn app(&self, command: Command) -> Result<String, String> {
        let data_dir = self.data_dir.clone();
        let reply = tokio::task::spawn_blocking(move || clinical_remote::send(&data_dir, command))
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        let mut text = reply.message;
        if let Some(data) = reply.data {
            text.push('\n');
            text.push_str(&pretty(&data));
        }
        if reply.ok { Ok(text) } else { Err(text) }
    }

    #[tool(
        description = "Saved scans, newest first: folder, when, size, file count and whether duplicates and images were checked."
    )]
    async fn list_scans(
        &self,
        Parameters(args): Parameters<ListScansArgs>,
    ) -> Result<String, String> {
        self.read(move |store| read::list_scans(store, args.limit))
            .await
    }

    #[tool(
        description = "A scan at a glance: totals, space by file type, the biggest top-level folders and files, and how much each finding could free. Start here."
    )]
    async fn scan_overview(
        &self,
        Parameters(args): Parameters<ScanArgs>,
    ) -> Result<String, String> {
        self.read(move |store| read::overview(store, args.scan_id))
            .await
    }

    #[tool(
        description = "Find files in a scan by path text, type, age, folder or duplicates, sorted by size, age or name. Each file has its size, age, risk and any cleanup rule it meets."
    )]
    async fn search_files(
        &self,
        Parameters(args): Parameters<SearchArgs>,
    ) -> Result<String, String> {
        self.read(move |store| {
            read::search(
                store,
                args.scan_id,
                read::Search {
                    query: args.query,
                    file_type: args.file_type,
                    older_than_days: args.older_than_days,
                    sort: args.sort,
                    folder: args.folder,
                    duplicates_only: args.duplicates_only,
                    limit: args.limit,
                    offset: args.offset,
                },
            )
        })
        .await
    }

    #[tool(
        description = "What is inside a folder of the scan: each child with its size and file count, largest first."
    )]
    async fn folder_sizes(
        &self,
        Parameters(args): Parameters<FolderArgs>,
    ) -> Result<String, String> {
        self.read(move |store| read::folder(store, args.scan_id, &args.path))
            .await
    }

    #[tool(
        description = "One kind of finding with its evidence: exact duplicate groups (with every copy), look-alike photo groups, cleanup candidates by rule, or empty folders. Each item carries its risk."
    )]
    async fn list_findings(
        &self,
        Parameters(args): Parameters<FindingsArgs>,
    ) -> Result<String, String> {
        self.read(move |store| read::findings(store, args.scan_id, args.kind.name(), args.limit))
            .await
    }

    #[tool(
        description = "How a folder changed between two scans of it: total size, the top-level folders that grew or shrank most, and big files that are new."
    )]
    async fn compare_scans(
        &self,
        Parameters(args): Parameters<CompareArgs>,
    ) -> Result<String, String> {
        self.read(move |store| read::compare(store, args.older_scan_id, args.newer_scan_id))
            .await
    }

    #[tool(
        description = "What the running app shows: tab, open scan, whether a scan or check is running, and the cleanup queue with any notes. Poll it after start_scan, run_image_check or queueing."
    )]
    async fn app_status(&self) -> Result<String, String> {
        self.app(Command::Status).await
    }

    #[tool(
        description = "Point at a file or folder in the app: opens its folder in the Space Map, selects it with its details, and shows the note beside it. Use it to show the user what you mean, one item per step of a tour."
    )]
    async fn show_in_app(&self, Parameters(args): Parameters<ShowArgs>) -> Result<String, String> {
        self.app(Command::ShowPath {
            path: args.path,
            note: args.note,
        })
        .await
    }

    #[tool(description = "Open a finding in the app's Clean up tab.")]
    async fn show_finding_in_app(
        &self,
        Parameters(args): Parameters<ShowFindingArgs>,
    ) -> Result<String, String> {
        self.app(Command::ShowFinding {
            finding: args.kind.finding(),
        })
        .await
    }

    #[tool(
        description = "Type a search into a tab of the app: Space filters files and lights up the map, Clean up narrows the finding, History narrows its list."
    )]
    async fn search_in_app(
        &self,
        Parameters(args): Parameters<AppSearchArgs>,
    ) -> Result<String, String> {
        let tab = match args.tab {
            AppTab::Space => Tab::Space,
            AppTab::CleanUp => Tab::CleanUp,
            AppTab::History => Tab::History,
        };
        self.app(Command::Search {
            tab,
            query: args.query,
        })
        .await
    }

    #[tool(
        description = "Start scanning a folder in the app. Scanning only reads. Poll app_status until scanning is false, then read the new scan."
    )]
    async fn start_scan(
        &self,
        Parameters(args): Parameters<StartScanArgs>,
    ) -> Result<String, String> {
        self.app(Command::StartScan { path: args.folder }).await
    }

    #[tool(
        description = "Run the duplicate and look-alike photo check on the scan open in the app. It reads every candidate file, so it can take a while; poll app_status until analysing is false."
    )]
    async fn run_image_check(&self) -> Result<String, String> {
        self.app(Command::RunImageCheck).await
    }

    #[tool(
        description = "Add items to the app's cleanup queue with your reason, shown beside each. Nothing moves. Exact duplicates need the copy that stays as keeper. Each item is checked against the scan and its file first; refused items are reported in app_status."
    )]
    async fn queue_for_cleanup(
        &self,
        Parameters(args): Parameters<QueueArgs>,
    ) -> Result<String, String> {
        self.app(Command::QueueItems {
            items: args
                .items
                .into_iter()
                .map(|item| QueueItem {
                    path: item.path,
                    keeper: item.keeper,
                })
                .collect(),
            reason: args.reason,
        })
        .await
    }

    #[tool(
        description = "Move everything in the app's queue to the Trash. Only call this after the user has said yes in this conversation to moving exactly these items, and pass their own words. Each item is checked again before it moves and can be restored from History."
    )]
    async fn move_queue_to_trash(
        &self,
        Parameters(args): Parameters<MoveArgs>,
    ) -> Result<String, String> {
        self.app(Command::MoveQueuedToTrash {
            approval: args.user_approval,
        })
        .await
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Clinical {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("clinical", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|error| error.to_string())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let data_dir = clinical_remote::data_dir()?;
    let service = Clinical::new(data_dir)
        .serve(rmcp::transport::stdio())
        .await?;
    service.waiting().await?;
    Ok(())
}
