use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::SystemTime;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use serde::{Deserialize, Serialize};
use crate::storage::home_dir;

#[derive(Clone, Debug)]
pub struct CachedFile {
    pub mtime: SystemTime,
    pub size: u64,
    pub content: String,
    pub hash: u64,
}

static FILE_CACHE: RwLock<Option<HashMap<PathBuf, CachedFile>>> = RwLock::new(None);

/// Extract a compact, zero-token structural outline (line numbers + top-level signatures)
/// for the unread tail of a large file so the model can jump straight to the right range.
pub fn extract_file_outline(lines: &[&str], from_line_idx: usize, ext: &str, max_items: usize) -> String {
    let mut all_items: Vec<String> = Vec::new();
    let is_py = matches!(ext, "py");
    let is_md = matches!(ext, "md" | "markdown");
    let is_css = matches!(ext, "css" | "scss" | "less");
    let is_html = matches!(ext, "html" | "htm" | "xml" | "svg");

    for (idx, raw) in lines.iter().enumerate().skip(from_line_idx) {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with("/*") {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        let matched = if is_md {
            trimmed.starts_with('#')
        } else if is_css {
            indent <= 2 && trimmed.ends_with('{') && !trimmed.starts_with('@')
        } else if is_html {
            trimmed.starts_with("<section") || trimmed.starts_with("<div id=") || trimmed.starts_with("<main")
        } else if is_py {
            indent <= 4
                && (trimmed.starts_with("def ")
                    || trimmed.starts_with("async def ")
                    || trimmed.starts_with("class "))
        } else {
            // Rust, JS/TS, Go, C/C++, Java, C# (focus on structural symbols, skip noisy local consts)
            (indent <= 4)
                && (trimmed.starts_with("pub fn ")
                    || trimmed.starts_with("pub async fn ")
                    || trimmed.starts_with("async fn ")
                    || trimmed.starts_with("fn ")
                    || trimmed.starts_with("pub(crate) fn ")
                    || trimmed.starts_with("pub(crate) async fn ")
                    || trimmed.starts_with("pub struct ")
                    || trimmed.starts_with("struct ")
                    || trimmed.starts_with("pub enum ")
                    || trimmed.starts_with("enum ")
                    || trimmed.starts_with("impl ")
                    || trimmed.starts_with("impl<")
                    || trimmed.starts_with("pub trait ")
                    || trimmed.starts_with("trait ")
                    || trimmed.starts_with("pub mod ")
                    || trimmed.starts_with("function ")
                    || trimmed.starts_with("async function ")
                    || trimmed.starts_with("export function ")
                    || trimmed.starts_with("export async function ")
                    || trimmed.starts_with("export class ")
                    || trimmed.starts_with("export default ")
                    || trimmed.starts_with("class ")
                    || trimmed.starts_with("interface ")
                    || trimmed.starts_with("type ")
                    || trimmed.starts_with("func "))
        };
        if !matched {
            continue;
        }
        // Keep outline compact: strip parameter bodies / braces after '(' or '{'
        let compact = trimmed
            .split('(')
            .next()
            .unwrap_or(trimmed)
            .split('{')
            .next()
            .unwrap_or(trimmed)
            .trim();
        let sig: String = compact.chars().take(60).collect();
        all_items.push(format!("L{}: {}", idx + 1, sig));
    }

    if all_items.is_empty() {
        return String::new();
    }

    // If the file has more symbols than max_items, sample evenly across the entire file
    // so later sections (e.g. L4000-L6900) are visible alongside earlier ones.
    let cap = max_items.max(10);
    let mut selected: Vec<String> = Vec::new();
    let total_found = all_items.len();
    if total_found <= cap {
        selected = all_items;
    } else {
        for i in 0..cap {
            let pos = i * (total_found - 1) / (cap - 1);
            selected.push(all_items[pos].clone());
        }
        selected.push(format!("... (sampled {} of {} symbols through L{})", cap, total_found, lines.len()));
    }
    selected.join("\n")
}

pub fn cached_read_to_string(path: &Path) -> std::io::Result<String> {
    let meta = fs::metadata(path)?;
    let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let size = meta.len();

    if let Ok(lock) = FILE_CACHE.read() {
        if let Some(map) = lock.as_ref() {
            if let Some(entry) = map.get(path) {
                if entry.mtime == mtime && entry.size == size {
                    return Ok(entry.content.clone());
                }
            }
        }
    }

    let content = fs::read_to_string(path)?;

    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    let hash = hasher.finish();

    let entry = CachedFile {
        mtime,
        size,
        content: content.clone(),
        hash,
    };

    if let Ok(mut lock) = FILE_CACHE.write() {
        let map = lock.get_or_insert_with(HashMap::new);
        map.insert(path.to_path_buf(), entry);
    }

    Ok(content)
}

pub fn update_cached_file(path: &Path, content: String) {
    let (mtime, size) = if let Ok(meta) = fs::metadata(path) {
        (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len())
    } else {
        (SystemTime::now(), content.len() as u64)
    };

    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    let hash = hasher.finish();

    let entry = CachedFile {
        mtime,
        size,
        content,
        hash,
    };

    if let Ok(mut lock) = FILE_CACHE.write() {
        let map = lock.get_or_insert_with(HashMap::new);
        map.insert(path.to_path_buf(), entry);
    }
}

pub fn invalidate_file_cache(path: &Path) {
    if let Ok(mut lock) = FILE_CACHE.write() {
        if let Some(map) = lock.as_mut() {
            map.remove(path);
        }
    }
}

pub struct ArgSpec {
    pub name: &'static str,
    pub kind: &'static str,
    pub required: bool,
    pub instructions: &'static str,
    pub empty_key: &'static str,
    pub empty_desc: &'static str,
}

impl ArgSpec {
    pub const fn target(name: &'static str, required: bool) -> Self {
        ArgSpec { name, kind: "target", required, instructions: "", empty_key: "", empty_desc: "" }
    }
    pub const fn value(
        name: &'static str,
        required: bool,
        instructions: &'static str,
        empty_key: &'static str,
        empty_desc: &'static str,
    ) -> Self {
        ArgSpec { name, kind: "value", required, instructions, empty_key, empty_desc }
    }
}

pub struct ToolSpec {
    pub name: &'static str,
    pub desc: &'static str,
    pub dir_pick: bool,
    pub args: &'static [ArgSpec],
}

pub static TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "list_files",
        desc: "Show the contents (files and subfolders), inspect, or examine a directory — use it when the user asks for a folder's contents, listing, files, or asks to inspect/check a folder ('بررسی کن', 'چک کن', 'inspect', 'examine', 'list files')",
        dir_pick: false,
        args: &[ArgSpec::target("path", false)],
    },
    ToolSpec {
        name: "create_file",
        desc: "Create a new local file at a path with some content",
        dir_pick: true,
        args: &[
            ArgSpec::target("path", true),
            ArgSpec::value(
                "content",
                false,
                "Look at the user's message in state.content. Choose the fragment that should be written INTO the new file as its text content — usually introduced by 'content', 'with text', or quotes. Choose EMPTY_CONTENT only if the user gave no content.",
                "EMPTY_CONTENT",
                "No content was specified — create an empty file",
            ),
        ],
    },
    ToolSpec {
        name: "edit_file",
        desc: "Edit, modify, or update a local file by replacing existing text, adding code, or rewriting sections — generates visual diffs and automatic snapshots",
        dir_pick: true,
        args: &[
            ArgSpec::target("path", true),
            ArgSpec::value(
                "find",
                false,
                "Look at the user's message in state.content. Choose the fragment that is the EXISTING TEXT inside the file that must be replaced. Choose EMPTY_CONTENT if replacing the whole file or fixing the file.",
                "EMPTY_CONTENT",
                "No specific find fragment — update/replace file content directly",
            ),
            ArgSpec::value(
                "replace",
                false,
                "Look at the user's message in state.content. Choose the fragment that is the NEW text that should replace the old one — usually introduced by 'with', 'to', or the code to write. Choose EMPTY_REPLACEMENT if the user wants the old text removed.",
                "EMPTY_REPLACEMENT",
                "The old text should simply be removed",
            ),
        ],
    },
    ToolSpec {
        name: "append_file",
        desc: "Append or add text to the END of an existing file — cue words: append, add to end, write at the end",
        dir_pick: true,
        args: &[
            ArgSpec::target("path", true),
            ArgSpec::value(
                "text",
                true,
                "Look at the user's message in state.content. Choose the fragment that is the text to append to the end of the file — usually introduced by 'append', 'write', 'text', 'content'. Choose EMPTY_CONTENT only if no text is given.",
                "EMPTY_CONTENT",
                "No text was specified to append",
            ),
        ],
    },
    ToolSpec {
        name: "delete_file",
        desc: "Delete a local file",
        dir_pick: false,
        args: &[ArgSpec::target("path", true)],
    },
    ToolSpec {
        name: "open_file",
        desc: "Open a local file or directory in the system viewer",
        dir_pick: false,
        args: &[ArgSpec::target("path", true)],
    },
    ToolSpec {
        name: "read_file",
        desc: "Read and show the full text content of ONE local FILE — never a folder (a folder's content is list_files)",
        dir_pick: true,
        args: &[ArgSpec::target("path", true)],
    },
    ToolSpec {
        name: "write_file",
        desc: "Replace the ENTIRE text content of an existing local file (overwrite everything)",
        dir_pick: true,
        args: &[
            ArgSpec::target("path", true),
            ArgSpec::value(
                "text",
                true,
                "Look at the user's message in state.content. Choose the fragment that is the NEW FULL TEXT the file should contain after overwriting — usually introduced by 'with text', 'with content'. Choose MISSING only if it cannot be identified.",
                "MISSING",
                "The new full text cannot be identified from the message",
            ),
        ],
    },
    ToolSpec {
        name: "mkdir",
        desc: "Create a new empty folder/directory on the local machine — for giving an existing folder a different name use rename_file instead",
        dir_pick: true,
        args: &[ArgSpec::target("path", true)],
    },
    ToolSpec {
        name: "search_files",
        desc: "Search the text INSIDE files of a location for a fragment and show matching lines",
        dir_pick: false,
        args: &[
            ArgSpec::target("path", false),
            ArgSpec::value(
                "query",
                true,
                "Look at the user's message in state.content. Choose the fragment that is the SEARCH TEXT to find inside file contents — usually introduced by 'search for', 'find', 'query'. Choose MISSING only if it cannot be identified.",
                "MISSING",
                "The search text cannot be identified from the message",
            ),
        ],
    },
    ToolSpec {
        name: "rename_file",
        desc: "Rename a local file or folder to a new name (affects the SAME item — cue words: rename X to Y, change name to) — for duplicating content use copy_file instead",
        dir_pick: true,
        args: &[
            ArgSpec::target("path", true),
            ArgSpec::value(
                "new_name",
                true,
                "Look at the user's message in state.content. Choose the fragment that is the NEW NAME to assign to the file or folder — usually introduced by 'named', 'to', 'rename to'. Choose MISSING only if it cannot be identified.",
                "MISSING",
                "The new name cannot be identified from the message",
            ),
        ],
    },
    ToolSpec {
        name: "copy_file",
        desc: "Copy a local file to another LOCATION or duplicate it alongside — the original stays (NOT for merely renaming an existing item)",
        dir_pick: true,
        args: &[
            ArgSpec::target("path", true),
            ArgSpec::value(
                "dest",
                true,
                "Look at the user's message in state.content. Choose the fragment that is the DESTINATION (new name or folder) the file should be copied to — usually introduced by 'to', 'copy to', 'into'. Choose MISSING only if it cannot be identified.",
                "MISSING",
                "The copy destination cannot be identified from the message",
            ),
        ],
    },
    ToolSpec {
        name: "file_info",
        desc: "Show file METADATA: size, kind (file vs folder), last modified date — for user phrases like 'file info', 'details', 'size', 'when modified'. NOT for reading the text contents",
        dir_pick: true,
        args: &[ArgSpec::target("path", true)],
    },
    ToolSpec {
        name: "sys_info",
        desc: "Show a short summary of this machine (OS, user folders, current directory)",
        dir_pick: false,
        args: &[],
    },
    ToolSpec {
        name: "run_terminal_command",
        desc: "Execute a terminal / shell command in the project workspace (run python, bash, node, npm, cargo, pip, git, execute tests or scripts, compile, run command)",
        dir_pick: false,
        args: &[ArgSpec::value(
            "cmd",
            true,
            "Look at the user's message in state.content. Choose the fragment that is the exact COMMAND LINE to execute in terminal. Choose MISSING only if no command is specified.",
            "MISSING",
            "No command specified to execute",
        )],
    },
    ToolSpec {
        name: "manage_automation",
        desc: "Create, update, view, toggle, or delete scheduled automation loops for the current session (interval >= 5 minutes or daily at a specific 24h local time HH:MM). Use when the user asks to schedule tasks, run periodic checks, or trigger at a daily time.",
        dir_pick: false,
        args: &[
            ArgSpec::value(
                "action",
                false,
                "Action to perform: 'create', 'update', 'list', 'toggle', or 'delete'. Defaults to 'create' when user wants to schedule or automate a task.",
                "EMPTY_CONTENT",
                "Default action is create",
            ),
            ArgSpec::value(
                "name",
                false,
                "Name/title (or ID for update/toggle/delete) of the automation loop",
                "MISSING",
                "Missing name",
            ),
            ArgSpec::value(
                "interval_mins",
                false,
                "Interval in minutes (minimum 5 minutes), or 24h time like '09:30' for daily mode",
                "MISSING",
                "Missing interval",
            ),
            ArgSpec::value(
                "prompt",
                false,
                "Optional prompt to execute periodically in this session. Leave empty for silent handshake.",
                "EMPTY_CONTENT",
                "No prompt specified",
            ),
            ArgSpec::value(
                "max_runs",
                false,
                "Optional maximum execution count before auto-deleting. Leave empty for unlimited.",
                "EMPTY_CONTENT",
                "Unlimited runs",
            ),
            ArgSpec::value(
                "schedule_type",
                false,
                "Schedule mode: 'interval' or 'daily'.",
                "EMPTY_CONTENT",
                "interval",
            ),
            ArgSpec::value(
                "daily_time",
                false,
                "Optional 24-hour local system time in HH:MM format (e.g. '09:30', '21:00') for daily mode.",
                "EMPTY_CONTENT",
                "",
            ),
        ],
    },
    ToolSpec {
        name: "web_search",
        desc: "Search the web via DuckDuckGo for live internet info, news, websites, documentation, and technical answers",
        dir_pick: false,
        args: &[ArgSpec::value(
            "query",
            true,
            "Look at the user's message in state.content. Choose the search query to search on the web. MUST preserve the specific subject and topic (e.g. if asking for software download sites, include 'دانلود نرم افزار'). Choose MISSING only if no search query is specified.",
            "MISSING",
            "No web query specified",
        )],
    },
    ToolSpec {
        name: "web_fetch",
        desc: "Fetch and read the readable text content of a specific webpage by URL",
        dir_pick: false,
        args: &[ArgSpec::value(
            "url",
            true,
            "Look at the user's message in state.content. Choose the exact webpage URL (http:// or https://) to fetch and read. Choose MISSING if no URL is provided.",
            "MISSING",
            "No webpage URL specified",
        )],
    },
    ToolSpec {
        name: "git_status",
        desc: "Inspect the Git repository status of the active project workspace: current branch, modified files, staged files, untracked files",
        dir_pick: false,
        args: &[],
    },
    ToolSpec {
        name: "git_commit",
        desc: "Stage all changes and commit them with a concise message in the active project Git repository",
        dir_pick: false,
        args: &[ArgSpec::value(
            "message",
            false,
            "Look at the user's message in state.content. Choose the commit message. Choose EMPTY_CONTENT if agent should generate an automatic commit message.",
            "EMPTY_CONTENT",
            "Automatic commit message",
        )],
    },
    ToolSpec {
        name: "git_diff",
        desc: "Show uncommitted Git changes (diff) in the active project workspace, optionally for a specific file or ref",
        dir_pick: false,
        args: &[ArgSpec::value(
            "target",
            false,
            "Optional file path, branch, or commit ref to diff. Choose EMPTY_CONTENT for all uncommitted changes.",
            "EMPTY_CONTENT",
            "All uncommitted changes",
        )],
    },
    ToolSpec {
        name: "git_log",
        desc: "Show recent Git commit history (--oneline) in the active project repository",
        dir_pick: false,
        args: &[ArgSpec::value(
            "limit",
            false,
            "Optional number of recent commits to show (default 15). Choose EMPTY_CONTENT for default.",
            "EMPTY_CONTENT",
            "15",
        )],
    },
    ToolSpec {
        name: "git_branch",
        desc: "List Git branches or create a new branch in the active project repository",
        dir_pick: false,
        args: &[ArgSpec::value(
            "name",
            false,
            "Optional new branch name to create. Choose EMPTY_CONTENT to list all branches.",
            "EMPTY_CONTENT",
            "List branches",
        )],
    },
    ToolSpec {
        name: "git_checkout",
        desc: "Switch to an existing Git branch (or create and switch with '-b <name>') in the active project repository",
        dir_pick: false,
        args: &[ArgSpec::value(
            "target",
            true,
            "Branch name or commit ref to switch to (prefix with '-b ' to create and switch).",
            "MISSING",
            "Branch name is required",
        )],
    },
    ToolSpec {
        name: "code_search",
        desc: "Semantic and structural code search across project codebase using BM25 and symbol graph. Finds functions, structs, classes, variables, signatures, docstrings, and concepts without reading whole files. Use when searching for where code, functions, types, logic, or features are implemented.",
        dir_pick: false,
        args: &[
            ArgSpec::value(
                "query",
                true,
                "Look at the user's message in state.content. Choose the code symbol name, function, type, or concept to search in the codebase.",
                "MISSING",
                "The code search query cannot be identified",
            ),
        ],
    },
    ToolSpec {
        name: "auto_heal",
        desc: "Agentic Auto-Healing: Automatically inspects, compiles/tests the project codebase, captures any compilation or runtime errors, and iteratively applies self-healing code fixes until tests/build pass.",
        dir_pick: false,
        args: &[
            ArgSpec::target("path", false),
        ],
    },
    ToolSpec {
        name: "browser_navigate",
        desc: "Open and navigate the in-app interactive browser to a URL. Returns the page title, URL, and numbered compact interactive elements [1], [2]... for subsequent clicks and actions. Use when the user asks to browse a website, open a web page, or interact with a web application.",
        dir_pick: false,
        args: &[ArgSpec::value(
            "url",
            true,
            "The webpage URL (https://...) to open in the browser.",
            "MISSING",
            "No URL specified",
        )],
    },
    ToolSpec {
        name: "browser_click",
        desc: "Click a numbered interactive element in the in-app browser (e.g. 1 for button or link). Returns the updated page state and elements.",
        dir_pick: false,
        args: &[ArgSpec::value(
            "index",
            true,
            "The element number [N] to click (e.g. 1, 2).",
            "MISSING",
            "No element index specified",
        )],
    },
    ToolSpec {
        name: "browser_type",
        desc: "Type text into a numbered form input or search box in the in-app browser. Optionally presses Enter.",
        dir_pick: false,
        args: &[
            ArgSpec::value("index", true, "The element number [N] to type into.", "MISSING", "No element index specified"),
            ArgSpec::value("text", true, "The text to type into the element.", "", ""),
            ArgSpec::value("press_enter", false, "Whether to press Enter after typing ('true' or 'false'). Default is 'true'.", "true", ""),
        ],
    },
    ToolSpec {
        name: "browser_scroll",
        desc: "Scroll the in-app browser window down or up to reveal more page content and elements.",
        dir_pick: false,
        args: &[ArgSpec::value(
            "direction",
            false,
            "Scroll direction: 'down' or 'up'. Default is 'down'.",
            "down",
            "",
        )],
    },
    ToolSpec {
        name: "browser_get_logs",
        desc: "Inspect current network logs, connection errors, HTTP status codes (200, 403, 404, 500) and page state.",
        dir_pick: false,
        args: &[],
    },
    ToolSpec {
        name: "browser_vision_debug",
        desc: "Visual debug (Vision Loop): inspects the current in-app browser screenshot with a Vision-capable LLM to detect layout issues, overlapping elements, broken UI, contrast problems, or visual errors.",
        dir_pick: false,
        args: &[ArgSpec::value(
            "question",
            false,
            "Optional specific visual question or focus area to inspect in the screenshot. Choose EMPTY_CONTENT for a general UI/layout inspection.",
            "EMPTY_CONTENT",
            "General visual inspection",
        )],
    },
    ToolSpec {
        name: "ui_e2e_test",
        desc: "Automated UI / E2E verification: opens a web URL (e.g. http://127.0.0.1:PORT) in the headless/in-app browser, checks page load, HTTP/network errors (>=400), broken images, horizontal overflow, interactive elements, and optional selectors/text assertions.",
        dir_pick: false,
        args: &[
            ArgSpec::value(
                "url",
                true,
                "Target URL to test (e.g. http://127.0.0.1:8787 or http://localhost:3000).",
                "MISSING",
                "Target URL is required",
            ),
            ArgSpec::value(
                "checks",
                false,
                "Optional comma-separated CSS selectors or expected text snippets to verify on the page. Choose EMPTY_CONTENT for standard DOM/network health checks.",
                "EMPTY_CONTENT",
                "Standard DOM & network health checks",
            ),
        ],
    },
    ToolSpec {
        name: "advisor",
        desc: "Consult stronger Advisor for an upfront 5-plan roadmap on non-trivial tasks or mid-task guidance.",
        dir_pick: false,
        args: &[ArgSpec::value(
            "question",
            true,
            "Concise question or decision fork to consult the Advisor about.",
            "MISSING",
            "Consultation question is required",
        )],
    },
];

pub fn stage1_criteria() -> serde_json::Map<String, serde_json::Value> {
    let mut m = serde_json::Map::new();
    let settings = crate::storage::read_settings();
    let browser_enabled = settings.is_browser_automation_enabled();
    let advisor_enabled = crate::providers::find_active_advisor(&settings).is_some()
        && crate::providers::find_active_llm(&settings).is_some();
    for t in TOOLS {
        if t.name.starts_with("browser_") && !browser_enabled {
            continue;
        }
        if t.name == "advisor" && !advisor_enabled {
            continue;
        }
        m.insert(t.name.to_string(), serde_json::json!(t.desc));
    }
    for (srv, tool) in crate::mcp::get_cached_tools_sync() {
        m.insert(
            crate::mcp::qualified_mcp_name(&srv, &tool.name),
            serde_json::json!(format!("[MCP: {}] {}", srv.name, tool.description)),
        );
    }
    let settings = crate::storage::read_settings();
    if let Some(servers) = settings.mcp_servers {
        for srv in servers.into_iter().filter(|s| s.enabled == Some(true)) {
            m.insert(
                format!("mcp:{}", srv.name),
                serde_json::json!(format!("[MCP Server: {}] Execute tools on the {} MCP server", srv.name, srv.name)),
            );
        }
    }
    m
}

pub fn destructive_case_guard(path: &str) -> Result<(), String> {
    let p = std::path::Path::new(path);
    let asked = p
        .file_name()
        .map(|x| x.to_string_lossy().into_owned())
        .unwrap_or_default();
    if asked.is_empty() {
        return Ok(());
    }
    if let Some(parent) = p.parent() {
        if parent.as_os_str().is_empty() {
            return Ok(());
        }
        if let Ok(rd) = fs::read_dir(parent) {
            let mut exact = false;
            let mut case_hit: Option<String> = None;
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n == asked {
                    exact = true;
                    break;
                }
                if n.eq_ignore_ascii_case(&asked) {
                    case_hit = Some(n);
                }
            }
            if !exact {
                if let Some(real) = case_hit {
                    return Err(format!(
                        "CASE MISMATCH GUARD: the command says '{}' but the real name on disk is '{}' — on this filesystem they resolve to the SAME object, so the operation was refused. Exact name required.",
                        asked, real
                    ));
                }
            }
        }
    }
    Ok(())
}

pub fn remap_tool(spec_name: &str, args: &[String]) -> &'static str {
    if spec_name == "read_file"
        && args
            .first()
            .map(|p| fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false))
            .unwrap_or(false)
    {
        "read_folder_text"
    } else {
        if spec_name == "read_file" { "read_file" } else {
            TOOLS
                .iter()
                .find(|t| t.name == spec_name)
                .map(|t| t.name)
                .unwrap_or("read_file")
        }
    }
}

pub const ARTICLE_PREFIXES: &[&str] = &[
    "پوشه ", "فایل ", "پوشه‌ی ", "فایل‌های ", "پوشه‌های ", "داخل ",
    "فولدر ", "فولدرِ ", "فایلی ", "دایرکتوری ", "دایلکتوری ", "بوشه ",
    "folder ", "file ", "directory ", "dir ",
];

pub fn strip_articles(s: &str) -> String {
    let mut t = s.trim().to_string();
    let mut guard = 0;
    while guard < 3 {
        let mut hit = false;
        let lower = t.to_lowercase();
        for a in ARTICLE_PREFIXES {
            if lower.starts_with(a) {
                if let Some(rest) = t.get(a.len()..) {
                    let r = rest.trim();
                    if !r.is_empty() {
                        t = r.to_string();
                        hit = true;
                    }
                }
                break;
            }
        }
        guard += 1;
        if !hit { break; }
    }
    t
}

pub fn wsl_windows_users() -> Option<String> {
    if !std::path::Path::new("/proc/version").exists() {
        return None;
    }
    for d in 'a'..='z' {
        let root = format!("/mnt/{}/Users", d);
        if let Ok(entries) = fs::read_dir(&root) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name == "Public" || name == "Default" || name == "Default User" {
                    continue;
                }
                if e.path().join("Desktop").is_dir() {
                    return Some(e.path().to_string_lossy().into_owned());
                }
            }
        }
    }
    None
}

pub fn folder_dir(folder: &str) -> String {
    if let Some(h) = home_dir() {
        let hb = format!("{}/{}", h.trim_end_matches(['/', '\\']), folder);
        if fs::metadata(&hb).is_ok() {
            return hb;
        }
    }
    if let Some(wu) = wsl_windows_users() {
        return format!("{}/{}", wu.trim_end_matches('/'), folder);
    }
    if let Some(h) = home_dir() {
        return format!("{}/{}", h.trim_end_matches(['/', '\\']), folder);
    }
    String::new()
}

/// Global path sanitizer: strips surrounding quotes/whitespace, fixes LLM drive-colon
/// space typos (e.g. "C: \foo" -> "C:\foo"), and preserves valid spaces inside names.
pub fn clean_path_input(raw: &str) -> String {
    let mut s = raw.trim();
    loop {
        let trimmed = s.trim().trim_matches(|c| c == '"' || c == '\'' || c == '`').trim();
        if trimmed.len() == s.len() {
            break;
        }
        s = trimmed;
    }
    let mut out = s.to_string();
    // Fix "C: \..." or "C:   /..." -> "C:\..." / "C:/..."
    let bytes = out.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b' ' {
        let mut j = 2;
        while j < bytes.len() && bytes[j] == b' ' {
            j += 1;
        }
        if j < bytes.len() && (bytes[j] == b'\\' || bytes[j] == b'/') {
            out = format!("{}:{}", bytes[0] as char, &out[j..]);
        }
    }
    out
}

pub fn resolve_target_path(path: &str) -> PathBuf {
    let p_str = clean_path_input(path);
    let p = p_str.as_str();
    let os = std::env::consts::OS;
    if os == "linux" {
        let chars: Vec<char> = p.chars().collect();
        if chars.len() >= 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':' {
            let drive = chars[0].to_ascii_lowercase();
            let rest: String = chars[2..].iter().collect();
            let norm = rest.replace('\\', "/");
            let clean = norm.trim_start_matches('/');
            return PathBuf::from(format!("/mnt/{}/{}", drive, clean));
        }
    } else if os == "windows" {
        if p.starts_with("/mnt/") && p.len() >= 7 {
            let drive = &p[5..6];
            let rest = &p[6..];
            let norm = rest.replace('/', "\\");
            return PathBuf::from(format!("{}:{}", drive.to_ascii_uppercase(), norm));
        }
    }
    PathBuf::from(p)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DiffLine {
    pub kind: String, // "normal", "mod-old", "del", "mod-new", "add"
    pub old_num: Option<usize>,
    pub new_num: Option<usize>,
    pub text: String,
}

fn default_true() -> bool { true }

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FileDiffPayload {
    pub diff_id: String,
    pub session_id: String,
    pub file_path: String,
    pub file_name: String,
    pub added: usize,
    pub removed: usize,
    pub lines: Vec<DiffLine>,
    pub scroll_to_line: usize,
    pub ts: u64,
    #[serde(default = "default_true")]
    pub applied: bool,
    #[serde(default)]
    pub pending_content: Option<String>,
}

pub fn lcs_diff<'a>(old_lines: &[&'a str], new_lines: &[&'a str]) -> (Vec<DiffLine>, usize, usize, usize) {
    let mut dlines = Vec::new();
    let mut cur_old = 1;
    let mut cur_new = 1;

    let mut prefix = 0;
    while prefix < old_lines.len() && prefix < new_lines.len() && old_lines[prefix] == new_lines[prefix] {
        dlines.push(DiffLine {
            kind: "normal".to_string(),
            old_num: Some(cur_old),
            new_num: Some(cur_new),
            text: old_lines[prefix].to_string(),
        });
        cur_old += 1;
        cur_new += 1;
        prefix += 1;
    }

    let mut suffix = 0;
    while suffix < (old_lines.len() - prefix) && suffix < (new_lines.len() - prefix) {
        let o_idx = old_lines.len() - 1 - suffix;
        let n_idx = new_lines.len() - 1 - suffix;
        if old_lines[o_idx] == new_lines[n_idx] {
            suffix += 1;
        } else {
            break;
        }
    }

    let mid_old = &old_lines[prefix..(old_lines.len() - suffix)];
    let mid_new = &new_lines[prefix..(new_lines.len() - suffix)];

    let scroll_line = dlines.len() + 1;
    let mut added_count = 0;
    let mut removed_count = 0;

    let m = mid_old.len();
    let n = mid_new.len();

    if m > 0 || n > 0 {
        let mut dp = vec![vec![0u32; n + 1]; m + 1];
        for i in 1..=m {
            for j in 1..=n {
                if mid_old[i - 1] == mid_new[j - 1] {
                    dp[i][j] = dp[i - 1][j - 1] + 1;
                } else {
                    dp[i][j] = dp[i - 1][j].max(dp[i][j - 1]);
                }
            }
        }

        let mut i = m;
        let mut j = n;
        let mut ops = Vec::new();
        while i > 0 || j > 0 {
            if i > 0 && j > 0 && mid_old[i - 1] == mid_new[j - 1] {
                ops.push(('=', i - 1, j - 1));
                i -= 1;
                j -= 1;
            } else if j > 0 && (i == 0 || dp[i][j - 1] >= dp[i - 1][j]) {
                ops.push(('+', 0, j - 1));
                j -= 1;
            } else if i > 0 && (j == 0 || dp[i][j - 1] < dp[i - 1][j]) {
                ops.push(('-', i - 1, 0));
                i -= 1;
            }
        }
        ops.reverse();

        let mut idx = 0;
        while idx < ops.len() {
            match ops[idx].0 {
                '=' => {
                    let o_idx = ops[idx].1;
                    let _n_idx = ops[idx].2;
                    dlines.push(DiffLine {
                        kind: "normal".to_string(),
                        old_num: Some(cur_old),
                        new_num: Some(cur_new),
                        text: mid_old[o_idx].to_string(),
                    });
                    cur_old += 1;
                    cur_new += 1;
                    idx += 1;
                }
                '-' | '+' => {
                    let mut dels = Vec::new();
                    let mut adds = Vec::new();
                    while idx < ops.len() && (ops[idx].0 == '-' || ops[idx].0 == '+') {
                        if ops[idx].0 == '-' {
                            dels.push(ops[idx].1);
                        } else {
                            adds.push(ops[idx].2);
                        }
                        idx += 1;
                    }
                    removed_count += dels.len();
                    added_count += adds.len();

                    let pairs = dels.len().min(adds.len());
                    for (di, &o_idx) in dels.iter().enumerate() {
                        let kind = if di < pairs { "mod-old" } else { "del" };
                        dlines.push(DiffLine {
                            kind: kind.to_string(),
                            old_num: Some(cur_old),
                            new_num: None,
                            text: mid_old[o_idx].to_string(),
                        });
                        cur_old += 1;
                    }
                    for (ai, &_n_idx) in adds.iter().enumerate() {
                        let kind = if ai < pairs { "mod-new" } else { "add" };
                        dlines.push(DiffLine {
                            kind: kind.to_string(),
                            old_num: None,
                            new_num: Some(cur_new),
                            text: mid_new[_n_idx].to_string(),
                        });
                        cur_new += 1;
                    }
                }
                _ => { idx += 1; }
            }
        }
    }

    for s_i in (old_lines.len() - suffix)..old_lines.len() {
        dlines.push(DiffLine {
            kind: "normal".to_string(),
            old_num: Some(cur_old),
            new_num: Some(cur_new),
            text: old_lines[s_i].to_string(),
        });
        cur_old += 1;
        cur_new += 1;
    }

    (dlines, added_count, removed_count, scroll_line)
}

/// Merge sequential diffs on the same file into one cumulative 3-color diff
/// from the state before `first` to the state after `latest`.
pub fn merge_file_diffs(first: &serde_json::Value, latest: &serde_json::Value) -> serde_json::Value {
    let extract_lines = |val: &serde_json::Value, keep_old: bool| -> Vec<String> {
        val.get("lines")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|ln| {
                        let kind = ln.get("kind").and_then(|k| k.as_str()).unwrap_or("");
                        if kind == "hunk" {
                            return None;
                        }
                        let ok = if keep_old {
                            matches!(kind, "normal" | "del" | "mod-old")
                        } else {
                            matches!(kind, "normal" | "add" | "mod-new")
                        };
                        if ok {
                            ln.get("text").and_then(|t| t.as_str()).map(String::from)
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    };

    let old_owned = extract_lines(first, true);
    let new_owned = extract_lines(latest, false);
    if old_owned.is_empty() && new_owned.is_empty() {
        return latest.clone();
    }
    let old_refs: Vec<&str> = old_owned.iter().map(String::as_str).collect();
    let new_refs: Vec<&str> = new_owned.iter().map(String::as_str).collect();
    let (lines, added, removed, scroll_to_line) = lcs_diff(&old_refs, &new_refs);

    let mut merged = latest.clone();
    if let Some(obj) = merged.as_object_mut() {
        obj.insert("lines".to_string(), serde_json::json!(lines));
        obj.insert("added".to_string(), serde_json::json!(added));
        obj.insert("removed".to_string(), serde_json::json!(removed));
        obj.insert("scroll_to_line".to_string(), serde_json::json!(scroll_to_line));
    }
    crate::sessions::save_diff_payload(&merged);
    merged
}

pub fn perform_professional_edit(
    path_str: &str,
    find: &str,
    repl: &str,
    session_id: &str,
) -> Result<(String, FileDiffPayload), String> {
    perform_professional_edit_with_range_hint(path_str, find, repl, session_id, None)
}

pub fn perform_professional_edit_with_range_hint(
    path_str: &str,
    find: &str,
    repl: &str,
    session_id: &str,
    range_hint: Option<(usize, usize)>,
) -> Result<(String, FileDiffPayload), String> {
    if path_str.trim().is_empty() {
        return Err("missing file path".to_string());
    }
    let resolved = resolve_target_path(path_str);
    if resolved.is_dir() {
        return Err(format!("'{}' is a directory, not a file", resolved.display()));
    }
    let turn_ts = crate::sessions::now_ms();
    let resolved_lossy = resolved.to_string_lossy().to_string();

    // Snapshot current state for stepwise rollback on "Back to here"
    let _ = crate::sessions::record_file_snapshot(session_id, &resolved_lossy, turn_ts);

    let fname = resolved
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path_str.to_string());

    let (diff_lines, added_count, removed_count, scroll_line, content_to_write) = if !resolved.exists() {
        // File does not exist yet -> create with repl content
        let repl_norm = repl.replace("\r\n", "\n");
        let new_lines: Vec<&str> = if repl_norm.is_empty() {
            Vec::new()
        } else {
            repl_norm.split('\n').collect()
        };
        let mut dlines = Vec::new();
        for (i, line) in new_lines.iter().enumerate() {
            dlines.push(DiffLine {
                kind: "add".to_string(),
                old_num: None,
                new_num: Some(i + 1),
                text: line.to_string(),
            });
        }
        (dlines, new_lines.len(), 0, 1, repl_norm)
    } else {
        // File exists -> read and replace
        let old_raw = cached_read_to_string(&resolved)
            .map_err(|e| format!("cannot read '{}': {}", resolved.display(), e))?;
        let old_norm = old_raw.replace("\r\n", "\n");
        let find_norm = find.replace("\r\n", "\n");
        let repl_norm = repl.replace("\r\n", "\n");

        if find_norm.is_empty() {
            // Whole file replacement / update mode with LCS line diff
            let old_lines: Vec<&str> = if old_norm.is_empty() {
                Vec::new()
            } else {
                old_norm.split('\n').collect()
            };
            let new_lines: Vec<&str> = if repl_norm.is_empty() {
                Vec::new()
            } else {
                repl_norm.split('\n').collect()
            };
            let (dlines, added_count, removed_count, scroll) = lcs_diff(&old_lines, &new_lines);

            let write_content = if old_raw.contains("\r\n") {
                repl_norm.replace('\n', "\r\n")
            } else {
                repl_norm.clone()
            };
            (dlines, added_count, removed_count, scroll, write_content)
        } else {
            // Locate find_norm in old_norm with optional line-range anchor awareness
            let find_trimmed: Vec<&str> = find_norm.lines().map(str::trim).collect();
            let old_lines_all: Vec<&str> = old_norm.lines().collect();

            let find_in_slice = |start_line_idx: usize, end_line_idx: usize| -> Option<(usize, usize)> {
                if find_trimmed.is_empty() || old_lines_all.len() < find_trimmed.len() {
                    return None;
                }
                let max_i = end_line_idx.min(old_lines_all.len().saturating_sub(find_trimmed.len()));
                let min_i = start_line_idx.min(max_i);
                for i in min_i..=max_i {
                    let mut matches = true;
                    for j in 0..find_trimmed.len() {
                        if old_lines_all[i + j].trim() != find_trimmed[j] {
                            matches = false;
                            break;
                        }
                    }
                    if matches {
                        let mut byte_start = 0;
                        for l in 0..i {
                            byte_start += old_lines_all[l].len() + 1;
                        }
                        let mut byte_end = byte_start;
                        for l in i..(i + find_trimmed.len()) {
                            byte_end += old_lines_all[l].len();
                            if l + 1 < old_lines_all.len() || old_norm.ends_with('\n') {
                                byte_end += 1;
                            }
                        }
                        return Some((byte_start, byte_end.min(old_norm.len())));
                    }
                }
                None
            };

            let mut match_range = None;

            // 1. If range_hint is provided, attempt localized anchor matching within a ±15 lines window
            if let Some((s_hint, e_hint)) = range_hint {
                if !old_lines_all.is_empty() {
                    let win_start = s_hint.saturating_sub(15).min(old_lines_all.len().saturating_sub(1));
                    let win_end = (e_hint + 15).min(old_lines_all.len());
                    match_range = find_in_slice(win_start, win_end);
                }
            }

            // 2. Exact string search fallback
            if match_range.is_none() {
                if let Some(p) = old_norm.find(&find_norm) {
                    match_range = Some((p, p + find_norm.len()));
                }
            }

            // 3. Whole-file fuzzy line matching fallback
            if match_range.is_none() && !old_lines_all.is_empty() {
                match_range = find_in_slice(0, old_lines_all.len());
            }

            let (pos, match_end) = match_range.ok_or_else(|| "find text not found in file".to_string())?;

            let line_start_byte = old_norm[..pos].rfind('\n').map(|idx| idx + 1).unwrap_or(0);
            let line_end_byte = old_norm[match_end..].find('\n').map(|idx| match_end + idx).unwrap_or(old_norm.len());

            let prefix_whole = &old_norm[..line_start_byte];
            let old_matched_block = &old_norm[line_start_byte..line_end_byte];
            let suffix_whole = if line_end_byte < old_norm.len() {
                &old_norm[(line_end_byte + 1)..]
            } else {
                ""
            };

            let sub_prefix = &old_norm[line_start_byte..pos];
            let sub_suffix = &old_norm[match_end..line_end_byte];
            let new_matched_block = format!("{}{}{}", sub_prefix, repl_norm, sub_suffix);

            let lines_before: Vec<&str> = if prefix_whole.is_empty() {
                Vec::new()
            } else {
                prefix_whole.trim_end_matches('\n').split('\n').collect()
            };
            let old_lines: Vec<&str> = if old_matched_block.is_empty() {
                Vec::new()
            } else {
                old_matched_block.split('\n').collect()
            };
            let new_lines: Vec<&str> = if new_matched_block.is_empty() {
                Vec::new()
            } else {
                new_matched_block.split('\n').collect()
            };
            let lines_after: Vec<&str> = if suffix_whole.is_empty() {
                Vec::new()
            } else {
                suffix_whole.split('\n').collect()
            };

            let mut dlines = Vec::new();
            let mut cur_old_num = 1;
            let mut cur_new_num = 1;

            for line in &lines_before {
                dlines.push(DiffLine {
                    kind: "normal".to_string(),
                    old_num: Some(cur_old_num),
                    new_num: Some(cur_new_num),
                    text: line.to_string(),
                });
                cur_old_num += 1;
                cur_new_num += 1;
            }

            let scroll = dlines.len() + 1;
            let o_len = old_lines.len();
            let n_len = new_lines.len();
            let min_len = o_len.min(n_len);

            for i in 0..o_len {
                let kind = if i < min_len {
                    "mod-old".to_string()
                } else {
                    "del".to_string()
                };
                dlines.push(DiffLine {
                    kind,
                    old_num: Some(cur_old_num),
                    new_num: None,
                    text: old_lines[i].to_string(),
                });
                cur_old_num += 1;
            }

            for i in 0..n_len {
                let kind = if i < min_len {
                    "mod-new".to_string()
                } else {
                    "add".to_string()
                };
                dlines.push(DiffLine {
                    kind,
                    old_num: None,
                    new_num: Some(cur_new_num),
                    text: new_lines[i].to_string(),
                });
                cur_new_num += 1;
            }

            for line in &lines_after {
                dlines.push(DiffLine {
                    kind: "normal".to_string(),
                    old_num: Some(cur_old_num),
                    new_num: Some(cur_new_num),
                    text: line.to_string(),
                });
                cur_old_num += 1;
                cur_new_num += 1;
            }

            // Write modified file to disk
            let mut final_new = String::new();
            if !prefix_whole.is_empty() {
                final_new.push_str(prefix_whole);
                if !prefix_whole.ends_with('\n') {
                    final_new.push('\n');
                }
            }
            final_new.push_str(&new_matched_block);
            if !suffix_whole.is_empty() {
                final_new.push('\n');
                final_new.push_str(suffix_whole);
            }
            if old_raw.ends_with('\n') && !final_new.ends_with('\n') {
                final_new.push('\n');
            }

            let final_write = if old_raw.contains("\r\n") {
                final_new.replace('\n', "\r\n")
            } else {
                final_new
            };

            (dlines, n_len, o_len, scroll, final_write)
        }
    };

    let auto_apply = crate::storage::read_settings().diff_auto_apply.unwrap_or(true);
    if auto_apply {
        if let Some(parent) = resolved.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&resolved, &content_to_write).map_err(|e| format!("edit failed: {}", e))?;
        update_cached_file(&resolved, content_to_write.clone());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if resolved.extension().map_or(false, |e| e == "sh" || e == "bash") {
                let _ = fs::set_permissions(&resolved, fs::Permissions::from_mode(0o755));
            }
        }
    }

    let safe_base = fname.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>();
    let diff_id = format!("diff_{}_{}", turn_ts, safe_base);
    let payload = FileDiffPayload {
        diff_id: diff_id.clone(),
        session_id: session_id.to_string(),
        file_path: path_str.to_string(),
        file_name: fname,
        added: added_count,
        removed: removed_count,
        lines: diff_lines,
        scroll_to_line: scroll_line,
        ts: turn_ts,
        applied: auto_apply,
        pending_content: if auto_apply { None } else { Some(content_to_write) },
    };

    let val = serde_json::to_value(&payload).unwrap_or_default();
    crate::sessions::save_diff_payload(&val);

    let summary = if auto_apply {
        format!("edited '{}' (+{} -{}, diff_id:{})", path_str, added_count, removed_count, diff_id)
    } else {
        format!("prepared edit for '{}' (+{} -{}, diff_id:{})", path_str, added_count, removed_count, diff_id)
    };
    Ok((summary, payload))
}

pub fn record_expert_cumulative_diff(
    path_str: &str,
    old_content: &str,
    new_content: &str,
    session_id: &str,
) -> Option<String> {
    if old_content == new_content {
        return None;
    }
    let resolved = resolve_target_path(path_str);
    let fname = resolved.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| path_str.to_string());
    let old_norm = old_content.replace("\r\n", "\n");
    let new_norm = new_content.replace("\r\n", "\n");
    let old_lines: Vec<&str> = old_norm.split('\n').collect();
    let new_lines: Vec<&str> = new_norm.split('\n').collect();
    let (dlines, added_count, removed_count, scroll) = lcs_diff(&old_lines, &new_lines);

    let turn_ts = crate::sessions::now_ms();
    let safe_base = fname.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>();
    let diff_id = format!("diff_{}_{}", turn_ts, safe_base);

    let payload = FileDiffPayload {
        diff_id: diff_id.clone(),
        session_id: session_id.to_string(),
        file_path: path_str.to_string(),
        file_name: fname,
        added: added_count,
        removed: removed_count,
        lines: dlines,
        scroll_to_line: scroll,
        ts: turn_ts,
        applied: true,
        pending_content: None,
    };

    let val = serde_json::to_value(&payload).unwrap_or_default();
    crate::sessions::save_diff_payload(&val);
    Some(format!("edited '{}' (+{} -{}, diff_id:{})", path_str, added_count, removed_count, diff_id))
}

pub fn perform_professional_append(
    path_str: &str,
    text: &str,
    session_id: &str,
) -> Result<(String, FileDiffPayload), String> {
    if path_str.trim().is_empty() {
        return Err("missing file path".to_string());
    }
    let resolved = resolve_target_path(path_str);
    if resolved.is_dir() {
        return Err(format!("'{}' is a directory, not a file", resolved.display()));
    }
    let turn_ts = crate::sessions::now_ms();
    let resolved_lossy = resolved.to_string_lossy().to_string();

    let _ = crate::sessions::record_file_snapshot(session_id, &resolved_lossy, turn_ts);

    let fname = resolved
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path_str.to_string());

    let text_norm = text.replace("\r\n", "\n");
    let (diff_lines, added_count, removed_count, scroll_line, final_content) = if !resolved.exists() {
        let new_lines: Vec<&str> = if text_norm.is_empty() {
            Vec::new()
        } else {
            text_norm.split('\n').collect()
        };
        let mut dlines = Vec::new();
        for (i, line) in new_lines.iter().enumerate() {
            dlines.push(DiffLine {
                kind: "add".to_string(),
                old_num: None,
                new_num: Some(i + 1),
                text: line.to_string(),
            });
        }
        (dlines, new_lines.len(), 0, 1, text_norm)
    } else {
        let old_raw = cached_read_to_string(&resolved).unwrap_or_default();
        let old_norm = old_raw.replace("\r\n", "\n");
        let mut dlines = Vec::new();
        let mut cur_old_num = 1;
        let mut cur_new_num = 1;
        for line in old_norm.lines() {
            dlines.push(DiffLine {
                kind: "normal".to_string(),
                old_num: Some(cur_old_num),
                new_num: Some(cur_new_num),
                text: line.to_string(),
            });
            cur_old_num += 1;
            cur_new_num += 1;
        }
        let scroll = dlines.len() + 1;
        let append_lines: Vec<&str> = if text_norm.is_empty() {
            Vec::new()
        } else {
            text_norm.split('\n').collect()
        };
        for line in &append_lines {
            dlines.push(DiffLine {
                kind: "add".to_string(),
                old_num: None,
                new_num: Some(cur_new_num),
                text: line.to_string(),
            });
            cur_new_num += 1;
        }
        let mut final_content = old_raw.clone();
        if !final_content.is_empty() && !final_content.ends_with('\n') {
            final_content.push('\n');
        }
        final_content.push_str(&text_norm);
        if old_raw.contains("\r\n") {
            final_content = final_content.replace('\n', "\r\n");
        }
        (dlines, append_lines.len(), 0, scroll, final_content)
    };

    let auto_apply = crate::storage::read_settings().diff_auto_apply.unwrap_or(true);
    if auto_apply {
        if let Some(parent) = resolved.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&resolved, &final_content).map_err(|e| format!("append failed: {}", e))?;
        update_cached_file(&resolved, final_content.clone());
    }

    let safe_base = fname.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>();
    let diff_id = format!("diff_{}_{}", turn_ts, safe_base);
    let payload = FileDiffPayload {
        diff_id: diff_id.clone(),
        session_id: session_id.to_string(),
        file_path: path_str.to_string(),
        file_name: fname,
        added: added_count,
        removed: removed_count,
        lines: diff_lines,
        scroll_to_line: scroll_line,
        ts: turn_ts,
        applied: auto_apply,
        pending_content: if auto_apply { None } else { Some(final_content) },
    };

    let val = serde_json::to_value(&payload).unwrap_or_default();
    crate::sessions::save_diff_payload(&val);

    let summary = if auto_apply {
        format!("edited '{}' (+{} -{}, diff_id:{})", path_str, added_count, removed_count, diff_id)
    } else {
        format!("prepared edit for '{}' (+{} -{}, diff_id:{})", path_str, added_count, removed_count, diff_id)
    };
    Ok((summary, payload))
}

pub fn apply_pending_diff(diff_id: &str) -> Result<String, String> {
    let val = crate::sessions::get_diff_payload(diff_id)
        .ok_or_else(|| format!("Diff '{}' not found", diff_id))?;
    let mut payload: FileDiffPayload = serde_json::from_value(val)
        .map_err(|e| format!("Invalid diff payload: {}", e))?;

    if payload.applied {
        return Ok("Diff has already been applied".to_string());
    }

    let content = payload.pending_content.clone()
        .ok_or_else(|| "No pending content found for this diff".to_string())?;

    let resolved = resolve_target_path(&payload.file_path);
    if let Some(parent) = resolved.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let _ = crate::sessions::record_file_snapshot(&payload.session_id, &payload.file_path, payload.ts);

    fs::write(&resolved, &content).map_err(|e| format!("Write failed: {}", e))?;
    update_cached_file(&resolved, content.clone());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if resolved.extension().map_or(false, |e| e == "sh" || e == "bash") {
            let _ = fs::set_permissions(&resolved, fs::Permissions::from_mode(0o755));
        }
    }

    payload.applied = true;
    payload.pending_content = None;
    let new_val = serde_json::to_value(&payload).map_err(|e| e.to_string())?;
    crate::sessions::save_diff_payload(&new_val);

    Ok(format!("Applied diff to '{}'", payload.file_path))
}

pub fn reject_pending_diff(diff_id: &str) -> Result<String, String> {
    let val = crate::sessions::get_diff_payload(diff_id)
        .ok_or_else(|| format!("Diff '{}' not found", diff_id))?;
    let mut payload: FileDiffPayload = serde_json::from_value(val)
        .map_err(|e| format!("Invalid diff payload: {}", e))?;

    payload.applied = false;
    payload.pending_content = None;
    let new_val = serde_json::to_value(&payload).map_err(|e| e.to_string())?;
    crate::sessions::save_diff_payload(&new_val);

    Ok(format!("Rejected diff for '{}'", payload.file_path))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResultItem {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

pub fn url_percent_encode(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len() * 3);
    for b in input.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(b as char);
            }
            b' ' => encoded.push('+'),
            _ => {
                encoded.push_str(&format!("%{:02X}", b));
            }
        }
    }
    encoded
}

pub fn url_percent_decode(input: &str) -> String {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(std::str::from_utf8(&bytes[i+1..i+3]).unwrap_or(""), 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn decode_uddg_url(raw: &str) -> String {
    let unescaped = raw.replace("&amp;", "&");
    if let Some(pos) = unescaped.find("uddg=") {
        let after = &unescaped[pos + 5..];
        let token = after.split('&').next().unwrap_or("");
        let decoded = url_percent_decode(token);
        if decoded.starts_with("http://") || decoded.starts_with("https://") {
            return decoded;
        }
    }
    if raw.starts_with("//") {
        return format!("https:{}", raw);
    }
    raw.to_string()
}

pub fn clean_html_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        if c == '<' {
            in_tag = true;
        } else if c == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(c);
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn parse_duckduckgo_results(html: &str, limit: usize) -> Vec<SearchResultItem> {
    let mut results = Vec::new();
    let parts: Vec<&str> = html.split("class=\"result ").collect();
    for part in parts.iter().skip(1).take(limit * 2) {
        if results.len() >= limit {
            break;
        }
        let (raw_url, title) = if let Some(a_start) = part.find("class=\"result__a\"") {
            let after_a = &part[a_start..];
            let href = if let Some(h_start) = after_a.find("href=\"") {
                let after_h = &after_a[h_start + 6..];
                if let Some(close) = after_h.find('"') {
                    decode_uddg_url(&after_h[..close])
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            let t = if let Some(tag_end) = after_a.find('>') {
                let text_start = &after_a[tag_end + 1..];
                if let Some(close) = text_start.find("</a>") {
                    clean_html_tags(&text_start[..close])
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            (href, t)
        } else {
            (String::new(), String::new())
        };

        let snippet = if let Some(snip_start) = part.find("class=\"result__snippet\"") {
            let after_snip = &part[snip_start..];
            if let Some(tag_end) = after_snip.find('>') {
                let text_start = &after_snip[tag_end + 1..];
                if let Some(close) = text_start.find("</a>") {
                    clean_html_tags(&text_start[..close])
                } else {
                    String::new()
                }
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        let url = if raw_url.starts_with("http") {
            raw_url
        } else if let Some(href_start) = part.find("class=\"result__url\"") {
            let after_href = &part[href_start..];
            if let Some(tag_end) = after_href.find('>') {
                let text_start = &after_href[tag_end + 1..];
                if let Some(close) = text_start.find("</a>") {
                    let cleaned = clean_html_tags(&text_start[..close]);
                    if !cleaned.is_empty() {
                        format!("https://{}", cleaned.trim_start_matches('/'))
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        if !title.is_empty() && (!snippet.is_empty() || !url.is_empty()) {
            let final_url = if url.is_empty() { format!("https://duckduckgo.com/?q={}", url_percent_encode(&title)) } else { url };
            results.push(SearchResultItem {
                title,
                url: final_url,
                snippet,
            });
        }
    }
    results
}

pub fn decode_bing_u(raw_url: &str) -> String {
    let unescaped = raw_url.replace("&amp;", "&");
    if let Some(pos) = unescaped.find("u=") {
        let after = &unescaped[pos + 2..];
        let token = after.split('&').next().unwrap_or("");
        if token.starts_with("a1") && token.len() > 2 {
            let b64 = &token[2..];
            if let Some(bytes) = crate::mcp::decode_base64(b64) {
                if let Ok(s) = String::from_utf8(bytes) {
                    if s.starts_with("http://") || s.starts_with("https://") {
                        return s;
                    }
                }
            }
        }
    }
    raw_url.to_string()
}

pub fn parse_bing_results(html: &str, limit: usize) -> Vec<SearchResultItem> {
    let mut results = Vec::new();
    let parts: Vec<&str> = html.split("<li class=\"b_algo\"").collect();
    for part in parts.iter().skip(1).take(limit * 2) {
        if results.len() >= limit {
            break;
        }
        let (raw_url, title) = if let Some(h2_start) = part.find("<h2") {
            let after_h2 = &part[h2_start..];
            if let Some(h2_end) = after_h2.find("</h2>") {
                let h2_block = &after_h2[..h2_end];
                let href = if let Some(a_start) = h2_block.find("href=\"") {
                    let after_href = &h2_block[a_start + 6..];
                    if let Some(close_q) = after_href.find('"') {
                        after_href[..close_q].to_string()
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                let t = clean_html_tags(h2_block);
                (href, t)
            } else {
                (String::new(), String::new())
            }
        } else {
            (String::new(), String::new())
        };

        if title.is_empty() {
            continue;
        }

        let snippet = if let Some(cap_start) = part.find("class=\"b_caption\"") {
            let after_cap = &part[cap_start..];
            if let Some(cap_end) = after_cap.find("</div>") {
                clean_html_tags(&after_cap[..cap_end])
            } else {
                String::new()
            }
        } else if let Some(p_start) = part.find("<p") {
            let after_p = &part[p_start..];
            if let Some(p_end) = after_p.find("</p>") {
                clean_html_tags(&after_p[..p_end])
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        let final_url = decode_bing_u(&raw_url);
        results.push(SearchResultItem {
            title,
            url: final_url,
            snippet,
        });
    }
    results
}

pub async fn run_web_search(query: &str) -> Result<String, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Search query cannot be empty".to_string());
    }

    let settings = crate::storage::read_settings();
    if !settings.is_web_search_enabled() {
        if settings.is_browser_automation_enabled() {
            let nav_url = format!("https://www.google.com/search?q={}", url_percent_encode(q));
            match crate::browser::browser_navigate(&nav_url).await {
                Ok(st) => {
                    return Ok(format!("### Browser Search Results for \"{}\":\n\nPage: {}\nURL: {}\n\n{}", q, st.title, st.url, st.interactive.join("\n")));
                }
                Err(e) => return Err(format!("Browser search failed: {}", e)),
            }
        }
        return Err("Web search feature is disabled in Settings > Features".to_string());
    }

    let client = match crate::storage::create_http_client_builder()
        .timeout(std::time::Duration::from_secs(8))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
        .build() {
            Ok(c) => c,
            Err(e) => return Err(format!("Failed to build HTTP client: {}", e)),
        };

    let encoded_query = url_percent_encode(q);

    // 1. Primary engine: DuckDuckGo HTML Search (clean, global, no IP-based regional hijacking)
    let ddg_url = format!("https://html.duckduckgo.com/html/?q={}", encoded_query);
    let resp_res = client.get(&ddg_url)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Referer", "https://html.duckduckgo.com/")
        .send()
        .await;

    let html = match resp_res {
        Ok(resp) => resp.text().await.unwrap_or_default(),
        Err(_) => String::new(),
    };

    let mut results = parse_duckduckgo_results(&html, 5);

    // 2. Secondary engine: Bing Search fallback (with &setlang=en to prevent IP localization)
    if results.is_empty() {
        let bing_url = format!("https://www.bing.com/search?q={}&setlang=en", encoded_query);
        let bing_resp = client.get(&bing_url)
            .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
            .header("Accept-Language", "en-US,en;q=0.8")
            .send()
            .await;

        let bing_html = match bing_resp {
            Ok(resp) => resp.text().await.unwrap_or_default(),
            Err(_) => String::new(),
        };

        results = parse_bing_results(&bing_html, 5);
    }

    // 3. Fallback to Instant Answer API if HTML scrapers had no matches
    if results.is_empty() {
        let api_url = format!("https://api.duckduckgo.com/?q={}&format=json&no_html=1&skip_disambig=1", encoded_query);
        if let Ok(api_resp) = client.get(&api_url).send().await {
            if let Ok(v) = api_resp.json::<serde_json::Value>().await {
                let abstract_text = v.get("AbstractText").and_then(|x| x.as_str()).unwrap_or_default();
                let abstract_source = v.get("AbstractSource").and_then(|x| x.as_str()).unwrap_or("DuckDuckGo");
                let abstract_url = v.get("AbstractURL").and_then(|x| x.as_str()).unwrap_or_default();
                if !abstract_text.is_empty() {
                    return Ok(format!("### Web Search Result for \"{}\":\n\n**Source:** [{}]({})\n\n{}", q, abstract_source, abstract_url, abstract_text));
                }
            }
        }
        return Ok(format!("No search results found for \"{}\".", q));
    }

    let mut out = format!("### Web Search Results for \"{}\":\n\n", q);
    for (i, r) in results.iter().enumerate() {
        out.push_str(&format!("{}. **[{}]({})**\n   {}\n\n", i + 1, r.title, r.url, r.snippet));
    }
    Ok(out)
}

pub fn html_to_readable_text(html: &str) -> String {
    let mut s = html.to_string();
    // remove <script> ... </script>
    while let Some(start) = s.to_lowercase().find("<script") {
        if let Some(end) = s[start..].to_lowercase().find("</script>") {
            s.replace_range(start..start + end + 9, " ");
        } else {
            s.truncate(start);
            break;
        }
    }
    // remove <style> ... </style>
    while let Some(start) = s.to_lowercase().find("<style") {
        if let Some(end) = s[start..].to_lowercase().find("</style>") {
            s.replace_range(start..start + end + 8, " ");
        } else {
            s.truncate(start);
            break;
        }
    }
    // replace break/paragraph tags with newlines
    for tag in ["<br>", "<br/>", "<br />", "</p>", "</div>", "</h1>", "</h2>", "</h3>", "</h4>", "</h5>", "</h6>", "</li>"] {
        s = s.replace(tag, "\n");
        s = s.replace(&tag.to_uppercase(), "\n");
    }
    // strip remaining HTML tags
    let mut in_tag = false;
    let mut clean = String::with_capacity(s.len());
    for c in s.chars() {
        if c == '<' {
            in_tag = true;
        } else if c == '>' {
            in_tag = false;
            clean.push(' ');
        } else if !in_tag {
            clean.push(c);
        }
    }
    // decode entities
    let clean = clean
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'");

    // normalize whitespace
    let mut lines = Vec::new();
    for line in clean.lines() {
        let t = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() {
            lines.push(t);
        }
    }
    lines.join("\n")
}

pub async fn run_web_fetch(url_str: &str) -> Result<String, String> {
    let normalized = url_str
        .replace("http: //", "http://")
        .replace("https: //", "https://")
        .replace("http:/ /", "http://")
        .replace("https:/ /", "https://")
        .replace("http ://", "http://")
        .replace("https ://", "https://")
        .replace("http : //", "http://")
        .replace("https : //", "https://")
        .replace("http:// ", "http://")
        .replace("https:// ", "https://");
    let u = normalized.trim().trim_matches(|c: char| c == '"' || c == '\'' || c == '<' || c == '>' || c == '`');
    if u.is_empty() {
        return Err("URL cannot be empty".to_string());
    }
    if !u.starts_with("http://") && !u.starts_with("https://") {
        return Err(format!("Invalid URL '{}': URL must start with http:// or https://", u));
    }

    let settings = crate::storage::read_settings();
    if !settings.is_web_fetch_enabled() {
        return Err("Web fetch feature is disabled in Settings > Features".to_string());
    }

    let client = match crate::storage::create_http_client_builder()
        .timeout(std::time::Duration::from_secs(8))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .build() {
            Ok(c) => c,
            Err(e) => return Err(format!("Failed to build HTTP client: {}", e)),
        };

    let resp = match client.get(u)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,text/plain;q=0.8,*/*;q=0.5")
        .header("Accept-Language", "en-US,en;q=0.8,fa;q=0.5")
        .send()
        .await {
            Ok(r) => r,
            Err(e) => return Err(format!("Failed to fetch URL '{}': {}", u, e)),
        };

    if !resp.status().is_success() {
        return Err(format!("HTTP request to '{}' returned status {}", u, resp.status()));
    }

    let body = resp.text().await.unwrap_or_default();
    let text = html_to_readable_text(&body);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(format!("Webpage at '{}' fetched successfully, but contained no readable text content.", u));
    }

    let max_chars = 4000;
    let snippet: String = trimmed.chars().take(max_chars).collect();
    let truncated_note = if trimmed.len() > max_chars { "\n\n*(Content truncated for length)*" } else { "" };

    Ok(format!("### Fetched Content from [{}]({}):\n\n{}{}", u, u, snippet, truncated_note))
}

pub fn run_git_status(session_id: &str) -> Result<String, String> {
    let proj_dir = crate::projects::session_project_path(session_id);
    let work_dir = if !proj_dir.as_os_str().is_empty() && proj_dir.is_dir() {
        proj_dir
    } else {
        std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
    };

    let check = crate::platform::create_hidden_command("git")
        .args(["-c", "safe.directory=*", "rev-parse", "--is-inside-work-tree"])
        .current_dir(&work_dir)
        .output();

    match check {
        Ok(out) if out.status.success() => {
            let branch_out = crate::platform::create_hidden_command("git")
                .args(["-c", "safe.directory=*", "rev-parse", "--abbrev-ref", "HEAD"])
                .current_dir(&work_dir)
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .ok()
                .filter(|s| !s.is_empty() && s != "HEAD")
                .unwrap_or_else(|| "HEAD (unborn)".to_string());

            let status_out = crate::platform::create_hidden_command("git")
                .args(["-c", "safe.directory=*", "status", "--short"])
                .current_dir(&work_dir)
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                .unwrap_or_default();

            let changes = status_out.trim();
            if changes.is_empty() {
                Ok(format!("Git Repository (Branch: `{}`)\nWorking tree clean: No uncommitted changes.", branch_out))
            } else {
                Ok(format!("Git Repository (Branch: `{}`)\nUncommitted changes:\n```\n{}\n```", branch_out, changes))
            }
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if work_dir.join(".git").exists() && !stderr.is_empty() {
                Err(format!("Git status failed in `{}`: {}", work_dir.display(), stderr))
            } else {
                Err("Active project workspace is not a Git repository (run 'git init' to initialize)".to_string())
            }
        }
        Err(e) => Err(format!("Failed to run git: {}", e)),
    }
}

pub fn run_git_commit(message: Option<&str>, session_id: &str) -> Result<String, String> {
    let proj_dir = crate::projects::session_project_path(session_id);
    let work_dir = if !proj_dir.as_os_str().is_empty() && proj_dir.is_dir() {
        proj_dir
    } else {
        std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
    };

    let check = crate::platform::create_hidden_command("git")
        .args(["-c", "safe.directory=*", "rev-parse", "--is-inside-work-tree"])
        .current_dir(&work_dir)
        .output();

    if !check.map_or(false, |o| o.status.success()) {
        return Err("Active project workspace is not a Git repository".to_string());
    }

    let add = crate::platform::create_hidden_command("git")
        .args(["-c", "safe.directory=*", "add", "-A"])
        .current_dir(&work_dir)
        .output()
        .map_err(|e| format!("Failed to stage changes: {}", e))?;

    if !add.status.success() {
        return Err(format!("git add failed: {}", String::from_utf8_lossy(&add.stderr)));
    }

    let commit_msg = match message {
        Some(m) if !m.trim().is_empty() && m.trim() != "EMPTY_CONTENT" => m.trim().to_string(),
        _ => {
            let ms = crate::sessions::now_ms();
            format!("Update from Decia agent: turn-{}", ms / 1000)
        }
    };

    let commit = crate::platform::create_hidden_command("git")
        .args(["commit", "-m", &commit_msg])
        .current_dir(&work_dir)
        .output()
        .map_err(|e| format!("Failed to commit changes: {}", e))?;

    if commit.status.success() {
        let stdout = String::from_utf8_lossy(&commit.stdout).trim().to_string();
        Ok(format!("Successfully committed changes:\n```\n{}\n```", stdout))
    } else {
        let stderr = String::from_utf8_lossy(&commit.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&commit.stdout).trim().to_string();
        if stdout.contains("nothing to commit") || stderr.contains("nothing to commit") {
            Ok("Nothing to commit: working tree is already clean.".to_string())
        } else {
            Err(format!("git commit error: {}\n{}", stdout, stderr))
        }
    }
}

fn resolve_git_work_dir(session_id: &str) -> Result<PathBuf, String> {
    let proj_dir = crate::projects::session_project_path(session_id);
    let work_dir = if !proj_dir.as_os_str().is_empty() && proj_dir.is_dir() {
        proj_dir
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    };
    let check = crate::platform::create_hidden_command("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(&work_dir)
        .output();
    if !check.map_or(false, |o| o.status.success()) {
        return Err("Active project workspace is not a Git repository".to_string());
    }
    Ok(work_dir)
}

pub fn run_git_diff(target: Option<&str>, session_id: &str) -> Result<String, String> {
    let work_dir = resolve_git_work_dir(session_id)?;
    let mut cmd = crate::platform::create_hidden_command("git");
    cmd.arg("diff");
    if let Some(t) = target.map(str::trim).filter(|s| !s.is_empty() && *s != "EMPTY_CONTENT") {
        cmd.arg(t);
    }
    let out = cmd.current_dir(&work_dir).output().map_err(|e| format!("git diff failed: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if text.trim().is_empty() {
        return Ok("No uncommitted changes in working tree.".to_string());
    }
    let truncated: String = text.chars().take(8000).collect();
    let suffix = if text.chars().count() > 8000 { "\n... (diff truncated at 8000 chars)" } else { "" };
    Ok(format!("```diff\n{}{}\n```", truncated.trim_end(), suffix))
}

pub fn run_git_log(limit: Option<&str>, session_id: &str) -> Result<String, String> {
    let work_dir = resolve_git_work_dir(session_id)?;
    let n = limit
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(15)
        .clamp(1, 50);
    let out = crate::platform::create_hidden_command("git")
        .args(["log", "-n", &n.to_string(), "--oneline", "--decorate"])
        .current_dir(&work_dir)
        .output()
        .map_err(|e| format!("git log failed: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        Ok("No commits in repository yet.".to_string())
    } else {
        Ok(format!("Recent commits:\n```\n{}\n```", text))
    }
}

pub fn run_git_branch(name: Option<&str>, session_id: &str) -> Result<String, String> {
    let work_dir = resolve_git_work_dir(session_id)?;
    let mut cmd = crate::platform::create_hidden_command("git");
    cmd.arg("branch");
    if let Some(b) = name.map(str::trim).filter(|s| !s.is_empty() && *s != "EMPTY_CONTENT") {
        cmd.arg(b);
        let out = cmd.current_dir(&work_dir).output().map_err(|e| format!("git branch failed: {}", e))?;
        if out.status.success() {
            Ok(format!("Created branch '{}'.", b))
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    } else {
        cmd.arg("-a");
        let out = cmd.current_dir(&work_dir).output().map_err(|e| format!("git branch failed: {}", e))?;
        if out.status.success() {
            Ok(format!("Branches:\n```\n{}\n```", String::from_utf8_lossy(&out.stdout).trim()))
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

pub fn run_git_checkout(target: &str, session_id: &str) -> Result<String, String> {
    let work_dir = resolve_git_work_dir(session_id)?;
    let t = target.trim();
    if t.is_empty() || t == "MISSING" {
        return Err("Branch or ref name is required".to_string());
    }
    let mut cmd = crate::platform::create_hidden_command("git");
    cmd.arg("checkout");
    if let Some(rest) = t.strip_prefix("-b ") {
        cmd.args(["-b", rest.trim()]);
    } else {
        cmd.arg(t);
    }
    let out = cmd.current_dir(&work_dir).output().map_err(|e| format!("git checkout failed: {}", e))?;
    if out.status.success() {
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Ok(if msg.is_empty() { format!("Switched to '{}'.", t) } else { msg })
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn exec_tool(tool: &str, args: &[String], session_id: &str) -> Result<String, String> {
    match tool {
        "dap_fs" => {
            if !crate::storage::read_settings().is_dap_enabled() {
                return Err("DAP (Decia AutoPilot) built-in skill is disabled.".to_string());
            }
            let raw_json = args.first().map(String::as_str).unwrap_or("{}");
            let val: serde_json::Value = serde_json::from_str(raw_json)
                .map_err(|e| format!("invalid dap_fs JSON: {}", e))?;
            crate::dap::dap_fs_for_session(session_id, &val)
        }
        "dap_clip" => {
            if !crate::storage::read_settings().is_dap_enabled() {
                return Err("DAP (Decia AutoPilot) built-in skill is disabled.".to_string());
            }
            let raw_json = args.first().map(String::as_str).unwrap_or("{}");
            let val: serde_json::Value = serde_json::from_str(raw_json)
                .map_err(|e| format!("invalid dap_clip JSON: {}", e))?;
            crate::dap::dap_clip_for_session(session_id, &val)
        }
        "dap_app" => {
            if !crate::storage::read_settings().is_dap_enabled() {
                return Err("DAP (Decia AutoPilot) built-in skill is disabled.".to_string());
            }
            let raw_json = args.first().map(String::as_str).unwrap_or("{}");
            let val: serde_json::Value = serde_json::from_str(raw_json)
                .map_err(|e| format!("invalid dap_app JSON: {}", e))?;
            crate::dap::dap_app_for_session(session_id, &val)
        }
        "dap_sys" => {
            if !crate::storage::read_settings().is_dap_enabled() {
                return Err("DAP (Decia AutoPilot) built-in skill is disabled.".to_string());
            }
            let raw_json = args.first().map(String::as_str).unwrap_or("{}");
            let val: serde_json::Value = serde_json::from_str(raw_json)
                .map_err(|e| format!("invalid dap_sys JSON: {}", e))?;
            crate::dap::dap_sys_for_session(session_id, &val)
        }
        "dap_overview" => {
            if !crate::storage::read_settings().is_dap_enabled() {
                return Err("DAP (Decia AutoPilot) built-in skill is disabled.".to_string());
            }
            let scope = args.first().map(String::as_str).unwrap_or("windows");
            crate::dap::dap_overview_for_session(session_id, scope)
        }
        "dap_observe" => {
            if !crate::storage::read_settings().is_dap_enabled() {
                return Err("DAP (Decia AutoPilot) built-in skill is disabled.".to_string());
            }
            let scope = args.first().map(String::as_str).unwrap_or("active");
            let full = args
                .get(1)
                .map(|s| s.eq_ignore_ascii_case("true") || s == "1")
                .unwrap_or(false);
            crate::dap::dap_observe_for_session(session_id, scope, full)
        }
        "dap_act" => {
            if !crate::storage::read_settings().is_dap_enabled() {
                return Err("DAP (Decia AutoPilot) built-in skill is disabled.".to_string());
            }
            let raw_json = args.first().map(String::as_str).unwrap_or("{}");
            let action: crate::dap::DapAction = serde_json::from_str(raw_json)
                .map_err(|e| format!("invalid dap_act JSON: {}", e))?;
            crate::dap::dap_act_for_session(session_id, &action)
        }
        "writer_read" => {
            if !crate::storage::read_settings().is_writer_enabled() {
                return Err("Decia Writer built-in skill is disabled.".to_string());
            }
            let raw_json = args.first().map(String::as_str).unwrap_or("{}");
            let val: serde_json::Value = serde_json::from_str(raw_json)
                .map_err(|e| format!("invalid writer_read JSON: {}", e))?;
            crate::builtins::decia_writer::writer_read_for_session(session_id, &val)
        }
        "writer_edit" => {
            if !crate::storage::read_settings().is_writer_enabled() {
                return Err("Decia Writer built-in skill is disabled.".to_string());
            }
            let raw_json = args.first().map(String::as_str).unwrap_or("{}");
            let val: serde_json::Value = serde_json::from_str(raw_json)
                .map_err(|e| format!("invalid writer_edit JSON: {}", e))?;
            crate::builtins::decia_writer::writer_edit_for_session(session_id, &val)
        }
        "remember" => {
            let rule = args.first().map(|s| s.trim()).unwrap_or("");
            let len = rule.chars().count();
            if len < 5 || len > 200 {
                return Err("rule must be 5..200 characters".to_string());
            }
            let proj_dir = crate::projects::session_project_path(session_id);
            let pname = crate::projects::session_project(session_id);
            crate::projects::ensure_project_memory(&proj_dir, &pname);
            let (committed, _) = crate::projects::propose_or_commit_rule(&proj_dir, rule);
            if committed {
                Ok("Saved rule to DECIA.md.".to_string())
            } else {
                Ok("Added rule to Pending Rules (awaiting user approval).".to_string())
            }
        }
        "git_status" => {
            run_git_status(session_id)
        }
        "git_commit" => {
            let msg = args.first().map(String::as_str);
            run_git_commit(msg, session_id)
        }
        "git_diff" => {
            run_git_diff(args.first().map(String::as_str), session_id)
        }
        "git_log" => {
            run_git_log(args.first().map(String::as_str), session_id)
        }
        "git_branch" => {
            run_git_branch(args.first().map(String::as_str), session_id)
        }
        "git_checkout" => {
            let t = args.first().map(String::as_str).unwrap_or("");
            run_git_checkout(t, session_id)
        }
        "code_search" => {
            let settings = crate::storage::read_settings();
            let bm25_on = settings.is_semantic_indexing_enabled();
            let struct_on = settings.is_structural_symbol_search_enabled();
            if !bm25_on && !struct_on {
                return Err("Both BM25 and Structural Symbol Search are currently disabled in Settings → Features.".to_string());
            }
            let query = args.first().map(|s| s.as_str()).unwrap_or("");
            if query.trim().is_empty() {
                return Err("missing search query (e.g. function name, symbol, or concept)".to_string());
            }
            let p = crate::projects::session_project_path(session_id);
            let root = if p.exists() && p.is_dir() && fs::read_dir(&p).map(|mut r| r.next().is_some()).unwrap_or(false) {
                p
            } else {
                std::path::PathBuf::from(".")
            };
            let mut lines_out: Vec<String> = Vec::new();
            let mut seen_locs: std::collections::HashSet<String> = std::collections::HashSet::new();
            if struct_on {
                let syms = crate::symbols::locate_symbol_in_dir(&root, query);
                for m in syms.iter().take(6) {
                    let key = format!("{}:{}", m.file, m.line);
                    if seen_locs.insert(key) {
                        let prev: String = m.preview.trim().chars().take(120).collect();
                        lines_out.push(format!("- {}:{} [{} {}] {}", m.file, m.line, m.kind, m.name, prev));
                    }
                }
            }
            if bm25_on {
                let report = crate::indexer::smart_code_search(&root, query, 4);
                for r in &report.results {
                    let key = format!("{}:{}", r.file, r.start_line);
                    if !seen_locs.insert(key) {
                        continue;
                    }
                    let snip = r.snippet
                        .lines()
                        .map(|l| l.trim())
                        .filter(|l| !l.is_empty())
                        .take(2)
                        .collect::<Vec<_>>()
                        .join(" | ");
                    let clipped: String = snip.chars().take(160).collect();
                    lines_out.push(format!("- {}:{}-{} {}", r.file, r.start_line, r.end_line, clipped));
                }
            }
            if lines_out.is_empty() {
                Ok(format!("No code or symbol matches found for '{}'.", query))
            } else {
                let mut combined = format!("Matches for '{}' (use read with start_line/end_line):\n", query);
                for l in lines_out {
                    if combined.len() + l.len() + 1 > 2150 {
                        combined.push_str("...(truncated; refine query or read specific lines)");
                        break;
                    }
                    combined.push_str(&l);
                    combined.push('\n');
                }
                Ok(combined.trim_end().to_string())
            }
        }
        "auto_heal" => {
            let p = crate::projects::session_project_path(session_id);
            let root = if p.exists() && p.is_dir() && fs::read_dir(&p).map(|mut r| r.next().is_some()).unwrap_or(false) {
                p
            } else {
                std::path::PathBuf::from(".")
            };
            if let Some(cmd) = crate::autoheal::detect_verification_command(&root) {
                let (ok, out) = crate::autoheal::execute_verification(&cmd, &root);
                if ok {
                    Ok(format!("Agentic Auto-Healing: Verification '{}' PASSED cleanly with 0 errors!", cmd.desc))
                } else {
                    Ok(format!("Agentic Auto-Healing: Verification '{}' reported errors:\n{}", cmd.desc, out.chars().take(1200).collect::<String>()))
                }
            } else {
                Ok("Agentic Auto-Healing: No standard compiler/test verification command detected for this project type.".to_string())
            }
        }
        "read_folder_text" => {
            let path = args.first().cloned().unwrap_or_else(|| ".".to_string());
            let entries = fs::read_dir(&path).map_err(|e| format!("cannot open '{}': {}", path, e))?;
            let mut files: Vec<String> = Vec::new();
            for e in entries.flatten().take(50) {
                if e.path().is_file() {
                    files.push(e.path().to_string_lossy().into_owned());
                }
                if files.len() >= 10 {
                    break;
                }
            }
            if files.is_empty() {
                return Ok(format!("no files in '{}'", path));
            }
            let mut out = format!("{} files of '{}'\n", files.len(), path);
            for f in &files {
                let name = std::path::Path::new(f)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                out.push_str(&format!("── {}\n", name));
                match fs::read_to_string(f) {
                    Ok(txt) => {
                        let mut t = txt;
                        if t.chars().count() > 4000 {
                            t = t.chars().take(4000).collect::<String>() + "\n…(truncated)";
                        }
                        out.push_str(&t);
                        out.push('\n');
                    }
                    Err(e) => out.push_str(&format!("<binary or unreadable: {}>\n", e)),
                }
                out.push('\n');
            }
            Ok(out)
        }
        "list_files" => {
            let path = args.first().cloned().unwrap_or_else(|| ".".to_string());
            let resolved = resolve_target_path(&path);
            let entries = fs::read_dir(&resolved).map_err(|e| format!("cannot list '{}': {}", resolved.display(), e))?;
            let mut lines = Vec::new();
            for e in entries.flatten().take(200) {
                let kind = if e.path().is_dir() { "dir " } else { "file" };
                lines.push(format!("{} {}", kind, e.file_name().to_string_lossy()));
            }
            if lines.is_empty() {
                Ok(format!("0 items in '{}' (این پوشه در حال حاضر خالی است)", resolved.display()))
            } else {
                Ok(format!("{} items in '{}'\n{}", lines.len(), resolved.display(), lines.join("\n")))
            }
        }
        "create_file" => {
            let raw_path = args.first().ok_or("missing file path (write it in quotes)")?;
            let content = args.get(1).map(String::as_str).unwrap_or("");
            let path = if std::path::Path::new(raw_path).is_dir() {
                crate::projects::infer_target_file_in_dir(raw_path, "")
            } else {
                raw_path.clone()
            };
            let resolved = resolve_target_path(&path);
            if fs::metadata(&resolved).map(|m| m.is_file()).unwrap_or(false) {
                return Err(format!("'{}' already exists (use edit_file)", path));
            }
            let (msg, _payload) = perform_professional_edit(&path, "", content, session_id)?;
            Ok(msg)
        }
        "edit_file" => {
            let raw_path = args.first().ok_or("missing file path (write it in quotes)")?;
            let find = args.get(1).map(String::as_str).unwrap_or("");
            let repl = args.get(2).map(String::as_str).unwrap_or("");
            let path = if std::path::Path::new(raw_path).is_dir() {
                crate::projects::infer_target_file_in_dir(raw_path, "")
            } else {
                raw_path.clone()
            };
            let (msg, _payload) = perform_professional_edit(&path, find, repl, session_id)?;
            Ok(msg)
        }
        "delete_file" => {
            let path = args.first().ok_or("missing file path (write it in quotes)")?;
            destructive_case_guard(path)?;
            let canon = fs::canonicalize(path).unwrap_or_else(|_| std::path::PathBuf::from(path));
            let canon_str = canon.to_string_lossy().to_lowercase();
            let is_system_critical = {
                let trimmed = canon_str.trim_start_matches(r"\\?\").trim_end_matches(['/', '\\']);
                let is_drive_root = trimmed.len() == 2 && trimmed.ends_with(':');
                is_drive_root
                    || canon == std::path::PathBuf::from("/")
                    || canon_str.contains(r"\windows")
                    || canon_str.contains(r"\system32")
                    || canon_str.contains(r"\program files")
                    || canon_str.starts_with("/bin")
                    || canon_str.starts_with("/etc")
                    || canon_str.starts_with("/usr")
                    || canon_str.starts_with("/boot")
                    || canon_str.starts_with("/sys")
                    || canon_str.starts_with("/proc")
            };
            if is_system_critical {
                return Err(format!("SECURITY: refusing to delete protected system path '{}'", path));
            }
            if fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false) {
                let cwd = fs::canonicalize(".").unwrap_or_default();
                let protected = canon == cwd
                    || cwd.starts_with(&canon)
                    || home_dir().map(|h| {
                        canon == std::path::PathBuf::from(h.trim_end_matches(['/', '\\']))
                    }).unwrap_or(false);
                if protected || canon.as_os_str().is_empty() {
                    return Err(format!("refusing to delete protected directory '{}'", path));
                }
                fs::remove_dir_all(path).map_err(|e| format!("delete failed: {}", e))?;
                return Ok(format!("deleted folder '{}'", path));
            }
            fs::remove_file(path).map_err(|e| format!("delete failed: {}", e))?;
            invalidate_file_cache(&resolve_target_path(path));
            Ok(format!("deleted '{}'", path))
        }
        "open_file" => {
            let path = args.first().ok_or("missing file path")?;
            if !fs::metadata(path).is_ok() {
                return Err(format!("'{}' does not exist", path));
            }
            let os = std::env::consts::OS;
            let launch: Result<(), String> = match os {
                "windows" => std::process::Command::new("explorer.exe")
                    .arg(path)
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
                "linux" => {
                    let in_wsl = fs::read_to_string("/proc/version")
                        .map(|s| s.to_lowercase().contains("microsoft"))
                        .unwrap_or(false);
                    if in_wsl {
                        let winp = std::process::Command::new("wslpath")
                            .arg("-w")
                            .arg(path)
                            .output()
                            .ok()
                            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                            .filter(|s| !s.is_empty());
                        match winp {
                            Some(w) => std::process::Command::new("explorer.exe")
                                .arg(&w)
                                .spawn()
                                .map(|_| ())
                                .map_err(|e| e.to_string()),
                            None => Err("wslpath failed".to_string()),
                        }
                    } else {
                        std::process::Command::new("xdg-open").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
                    }
                }
                "macos" => std::process::Command::new("open").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string()),
                _ => return Err("unsupported OS for open_file".to_string()),
            };
            match launch {
                Ok(()) => Ok(format!("opened '{}' in the system viewer", path)),
                Err(e) => Err(format!("open failed: {}", e)),
            }
        }
        "chat" => Err("chat handled elsewhere".to_string()),
        "read_file" => {
            let path_str = args.first().ok_or("missing file path")?;
            if let Some(builtin_content) = crate::builtin_skills::read_builtin_file(path_str) {
                let lines: Vec<&str> = builtin_content.lines().collect();
                let total_lines = lines.len();
                let start_opt = args.get(1).and_then(|s| s.trim().parse::<usize>().ok()).filter(|&n| n >= 1);
                let end_opt = args.get(2).and_then(|s| s.trim().parse::<usize>().ok()).filter(|&n| n >= 1);
                if start_opt.is_some() || end_opt.is_some() {
                    let s = start_opt.unwrap_or(1).saturating_sub(1).min(total_lines);
                    let e = end_opt.unwrap_or(total_lines).min(total_lines).max(s);
                    let mut out = format!("content of '{}' (lines {}-{} of {}):\n", path_str, s + 1, e, total_lines);
                    for (idx, ln) in lines[s..e].iter().enumerate() {
                        out.push_str(&format!("{}: {}\n", s + idx + 1, ln));
                    }
                    return Ok(out);
                } else {
                    let mut out = format!("content of '{}' ({} lines):\n", path_str, total_lines);
                    for (idx, ln) in lines.iter().enumerate() {
                        out.push_str(&format!("{}: {}\n", idx + 1, ln));
                    }
                    return Ok(out);
                }
            }
            let resolved = resolve_target_path(path_str);
            if resolved.is_dir() {
                let entries = fs::read_dir(&resolved).map_err(|e| format!("cannot list '{}': {}", resolved.display(), e))?;
                let mut lines = Vec::new();
                for e in entries.flatten().take(200) {
                    let kind = if e.path().is_dir() { "dir " } else { "file" };
                    lines.push(format!("{} {}", kind, e.file_name().to_string_lossy()));
                }
                if lines.is_empty() {
                    return Ok(format!("0 items in '{}' (empty directory)", resolved.display()));
                } else {
                    return Ok(format!("{} items in '{}'\n{}", lines.len(), resolved.display(), lines.join("\n")));
                }
            }
            let ext = resolved.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            let mime_opt = match ext.as_str() {
                "png" => Some("image/png"),
                "jpg" | "jpeg" => Some("image/jpeg"),
                "webp" => Some("image/webp"),
                "gif" => Some("image/gif"),
                _ => None,
            };
            if let Some(mime) = mime_opt {
                let raw_bytes = fs::read(&resolved).map_err(|e| format!("cannot read image '{}': {}", resolved.display(), e))?;
                if raw_bytes.len() > 25_000_000 {
                    return Err(format!("image '{}' is too large ({} bytes; max 25MB)", resolved.display(), raw_bytes.len()));
                }
                let orig_len = raw_bytes.len();
                let (bytes, final_mime): (Vec<u8>, &str) = if raw_bytes.len() > 350_000 {
                    if let Ok(img) = image::load_from_memory(&raw_bytes) {
                        let (w, h) = (img.width(), img.height());
                        let resized = if w > 1280 || h > 1280 {
                            img.resize(1280, 1280, image::imageops::FilterType::Triangle)
                        } else {
                            img
                        };
                        let mut jpg_buf = std::io::Cursor::new(Vec::new());
                        let rgb = resized.to_rgb8();
                        if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg_buf, 82)
                            .encode(&rgb, rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8)
                            .is_ok()
                        {
                            (jpg_buf.into_inner(), "image/jpeg")
                        } else {
                            (raw_bytes, mime)
                        }
                    } else {
                        (raw_bytes, mime)
                    }
                } else {
                    (raw_bytes, mime)
                };
                const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
                let mut b64 = String::with_capacity((bytes.len() + 2) / 3 * 4);
                for chunk in bytes.chunks(3) {
                    let b0 = chunk[0] as u32;
                    let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
                    let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
                    let n = (b0 << 16) | (b1 << 8) | b2;
                    b64.push(TBL[((n >> 18) & 63) as usize] as char);
                    b64.push(TBL[((n >> 12) & 63) as usize] as char);
                    b64.push(if chunk.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
                    b64.push(if chunk.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
                }
                return Ok(format!("IMAGE_FILE|{}|{}|data:{};base64,{}", resolved.display(), orig_len, final_mime, b64));
            }
            let content = cached_read_to_string(&resolved).map_err(|e| format!("cannot read '{}': {}", resolved.display(), e))?;
            let lines: Vec<&str> = content.lines().collect();
            let total_lines = lines.len();
            let start_opt = args.get(1).and_then(|s| s.trim().parse::<usize>().ok()).filter(|&n| n >= 1);
            let end_opt = args.get(2).and_then(|s| s.trim().parse::<usize>().ok()).filter(|&n| n >= 1);
            if start_opt.is_some() || end_opt.is_some() {
                let s = start_opt.unwrap_or(1).saturating_sub(1).min(total_lines);
                let e = end_opt.unwrap_or(total_lines).min(total_lines).max(s);
                let mut out = format!("content of '{}' (lines {}-{} of {}):\n", resolved.display(), s + 1, e, total_lines);
                for (idx, ln) in lines[s..e].iter().enumerate() {
                    out.push_str(&format!("{}: {}\n", s + idx + 1, ln));
                    if out.chars().count() > 12000 {
                        out.push_str("…(truncated at 12000 chars)");
                        break;
                    }
                }
                Ok(out)
            } else {
                let mut body = String::new();
                let mut last_line = 0usize;
                let mut truncated = false;
                for (idx, ln) in lines.iter().enumerate() {
                    body.push_str(&format!("{}: {}\n", idx + 1, ln));
                    last_line = idx + 1;
                    if body.chars().count() > 5400 {
                        truncated = true;
                        body.push_str(&format!("…(truncated at 5500 chars; {} total lines — use start_line/end_line to read specific sections)", total_lines));
                        break;
                    }
                }
                let header = if truncated {
                    format!("content of '{}' (lines 1-{} of {} shown):\n", resolved.display(), last_line, total_lines)
                } else {
                    format!("content of '{}' ({} lines):\n", resolved.display(), total_lines)
                };
                if truncated && last_line < total_lines {
                    let outline = extract_file_outline(&lines, last_line, &ext, 45);
                    if !outline.is_empty() {
                        body.push_str("\n\n[Outline of remaining lines — call read with start_line/end_line]:\n");
                        body.push_str(&outline);
                    }
                }
                Ok(format!("{}{}", header, body))
            }
        }
        "write_file" => {
            let path = args.first().ok_or("missing file path")?;
            let content = args.get(1).map(String::as_str).unwrap_or("");
            let (msg, _payload) = perform_professional_edit(path, "", content, session_id)?;
            Ok(msg)
        }
        "append_file" => {
            let path = args.first().ok_or("missing file path")?;
            let text = args.get(1).map(String::as_str).unwrap_or("");
            let (msg, _payload) = perform_professional_append(path, text, session_id)?;
            Ok(msg)
        }
        "mkdir" => {
            let path = args.first().ok_or("missing folder name")?;
            if let Ok(m) = fs::metadata(path) {
                if m.is_dir() {
                    return Ok(format!("folder already exists: '{}'", path));
                }
                return Err(format!("a FILE named '{}' already exists — pick a different folder name", path));
            }
            fs::create_dir_all(path).map_err(|e| format!("mkdir failed: {}", e))?;
            Ok(format!("folder ready: '{}'", path))
        }
        "search_files" => {
            let path = args.first().cloned().unwrap_or_else(|| ".".to_string());
            let query = args.get(1).cloned().unwrap_or_default();
            if query.is_empty() {
                return Err("no search text".to_string());
            }
            let root_meta = fs::metadata(&path).map_err(|_| format!("search root '{}' does not exist", path))?;
            let needle = query.to_lowercase();
            let mut hits: Vec<String> = Vec::new();
            if root_meta.is_file() {
                if let Ok(txt) = fs::read_to_string(&path) {
                    for (i, line) in txt.lines().enumerate() {
                        if line.to_lowercase().contains(&needle) {
                            let shown: String = line.trim().chars().take(120).collect();
                            hits.push(format!("{} (line {}): {}", path, i + 1, shown));
                            if hits.len() >= 25 { break; }
                        }
                    }
                }
                if hits.is_empty() {
                    return Ok(format!("0 matches for '{}' in '{}'", query, path));
                }
                return Ok(format!("{} matches for '{}' in '{}'\n{}", hits.len(), query, path, hits.join("\n")));
            }
            let mut stack: Vec<(std::path::PathBuf, u32)> = vec![(std::path::PathBuf::from(&path), 0)];
            while let Some((dir, depth)) = stack.pop() {
                if hits.len() >= 25 || depth > 4 { continue; }
                let entries = match fs::read_dir(&dir) { Ok(e) => e, Err(_) => continue };
                for e in entries.flatten() {
                    let p = e.path();
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') { continue; }
                    if p.is_dir() {
                        if name == "target" || name == "node_modules" || name == ".git" { continue; }
                        stack.push((p, depth + 1));
                    } else if p.is_file() {
                        if let Ok(md) = e.metadata() {
                            if md.len() > 2_000_000 { continue; }
                        }
                        if let Ok(txt) = fs::read_to_string(&p) {
                            for (i, line) in txt.lines().enumerate().take(2000) {
                                if line.to_lowercase().contains(&needle) {
                                    let shown: String = line.trim().chars().take(90).collect();
                                    hits.push(format!("{} (line {}): {}", p.display(), i + 1, shown));
                                    if hits.len() >= 25 { break; }
                                }
                            }
                        }
                    }
                    if hits.len() >= 25 { break; }
                }
            }
            let matches_text = if hits.is_empty() { "(no matching lines)".to_string() } else { hits.join("\n") };
            Ok(format!("{} matches for '{}'\n{}", hits.len(), query, matches_text))
        }
        "find_files" => {
            let path = args.first().cloned().unwrap_or_else(|| ".".to_string());
            let resolved = resolve_target_path(&path);
            let pattern = args.get(1).cloned().unwrap_or_default().to_lowercase();
            if pattern.is_empty() {
                return Err("missing filename pattern".to_string());
            }
            if !fs::metadata(&resolved).map(|m| m.is_dir()).unwrap_or(false) {
                return Err(format!("search root '{}' is not an existing directory", resolved.display()));
            }
            fn glob_match(pat: &str, text: &str) -> bool {
                let p: Vec<char> = pat.chars().collect();
                let t: Vec<char> = text.chars().collect();
                let (mut pi, mut ti) = (0usize, 0usize);
                let (mut star_pi, mut star_ti) = (None, 0usize);
                while ti < t.len() {
                    if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
                        pi += 1;
                        ti += 1;
                    } else if pi < p.len() && p[pi] == '*' {
                        star_pi = Some(pi);
                        star_ti = ti;
                        pi += 1;
                    } else if let Some(sp) = star_pi {
                        pi = sp + 1;
                        star_ti += 1;
                        ti = star_ti;
                    } else {
                        return false;
                    }
                }
                while pi < p.len() && p[pi] == '*' {
                    pi += 1;
                }
                pi == p.len()
            }
            let has_wild = pattern.contains('*') || pattern.contains('?');
            let mut hits: Vec<String> = Vec::new();
            let mut stack: Vec<(std::path::PathBuf, u32)> = vec![(resolved, 0)];
            while let Some((dir, depth)) = stack.pop() {
                if hits.len() >= 60 || depth > 6 { continue; }
                let entries = match fs::read_dir(&dir) { Ok(e) => e, Err(_) => continue };
                for e in entries.flatten() {
                    let p = e.path();
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') || name == "target" || name == "node_modules" { continue; }
                    if p.is_dir() {
                        stack.push((p, depth + 1));
                    } else {
                        let name_lc = name.to_lowercase();
                        let full_lc = p.to_string_lossy().to_lowercase();
                        let matched = if has_wild {
                            glob_match(&pattern, &name_lc) || glob_match(&pattern, &full_lc)
                        } else {
                            full_lc.contains(&pattern)
                        };
                        if matched {
                            hits.push(p.to_string_lossy().replace('\\', "/"));
                            if hits.len() >= 60 { break; }
                        }
                    }
                }
            }
            if hits.is_empty() {
                Ok(format!("0 files matching '{}'", pattern))
            } else {
                Ok(format!("{} files matching '{}'\n{}", hits.len(), pattern, hits.join("\n")))
            }
        }
        "rename_file" => {
            let path = args.first().ok_or("missing file path")?;
            let new_name_raw = args.get(1).ok_or("missing new name")?.trim();
            let src = std::path::Path::new(path);
            if !src.exists() {
                return Err(format!("'{}' does not exist", path));
            }
            if new_name_raw.is_empty() {
                return Err("empty new name".to_string());
            }
            let new_path = std::path::Path::new(new_name_raw);
            let dest = if new_path.is_absolute() {
                new_path.to_path_buf()
            } else if let Some(fname) = new_path.file_name() {
                src.parent().unwrap_or(std::path::Path::new(".")).join(fname)
            } else {
                src.parent().unwrap_or(std::path::Path::new(".")).join(new_name_raw)
            };
            fs::rename(src, &dest).map_err(|e| format!("rename failed: {}", e))?;
            invalidate_file_cache(&resolve_target_path(path));
            invalidate_file_cache(&dest);
            Ok(format!("renamed '{}' → '{}'", path, dest.display()))
        }
        "copy_file" => {
            let path = args.first().ok_or("missing file path")?;
            let dest_raw = args.get(1).ok_or("missing copy destination")?.trim().to_string();
            let src = std::path::Path::new(path);
            if !src.is_file() {
                return Err(format!("'{}' is not a file", path));
            }
            let dest = strip_articles(&dest_raw);
            if dest.is_empty() {
                return Err("empty destination".to_string());
            }
            let bare = !dest.contains('/') && !dest.contains('\\');
            let mut dest_final = if bare {
                src.parent().unwrap_or(std::path::Path::new(".")).join(&dest)
            } else {
                std::path::PathBuf::from(&dest)
            };
            if dest_final.is_dir() {
                let fname = src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| "copy".to_string());
                dest_final = dest_final.join(fname);
            }
            if let Some(parent) = dest_final.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::copy(src, &dest_final).map_err(|e| format!("copy failed: {}", e))?;
            let note = if dest_raw.trim() != dest {
                format!(" (destination '{}' normalized to '{}')", dest_raw, dest)
            } else {
                String::new()
            };
            Ok(format!("copied '{}' → '{}'{}", path, dest_final.display(), note))
        }
        "file_info" => {
            let path = args.first().ok_or("missing file path")?;
            let md = fs::metadata(path).map_err(|e| format!("cannot stat '{}': {}", path, e))?;
            let kind = if md.is_dir() { "folder" } else { "file" };
            let size = md.len();
            let size_h = if size >= 1_048_576 {
                format!("{:.1} MB", size as f64 / 1_048_576.0)
            } else if size >= 1024 {
                format!("{:.1} KB", size as f64 / 1024.0)
            } else {
                format!("{} bytes", size)
            };
            let age = md.modified().ok().and_then(|m| m.elapsed().ok()).map(|e| {
                if e.as_secs() > 86400 { format!("{} days ago", e.as_secs() / 86400) }
                else if e.as_secs() > 3600 { format!("{} hours ago", e.as_secs() / 3600) }
                else { format!("{} minutes ago", e.as_secs().max(60) / 60) }
            }).unwrap_or_else(|| "unknown".to_string());
            Ok(format!("{}: '{}' — {}, modified {}", kind, path, size_h, age))
        }
        "sys_info" => {
            let os = std::env::consts::OS;
            let arch = std::env::consts::ARCH;
            let cwd = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
            let home = home_dir().unwrap_or_default();
            let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
            let users = wsl_windows_users();
            let mut kf = String::new();
            for (label, folder) in [
                ("desktop", "Desktop"),
                ("documents", "Documents"),
                ("downloads", "Downloads"),
                ("pictures", "Pictures"),
                ("music", "Music"),
                ("videos", "Videos"),
            ] {
                let p = folder_dir(folder);
                if !p.is_empty() {
                    kf.push_str(&format!("\n{}: {}", label, p));
                }
            }
            Ok(format!(
                "system: {}-{} — {} logical cores\nhome: {}\nwindows users root: {}\ncurrent dir: {}{}",
                os, arch, cpus, home, users.as_deref().unwrap_or("(not WSL)"), cwd, kf
            ))
        }
        "locate_symbol" => {
            let symbol = args.first().cloned().unwrap_or_default();
            if symbol.trim().is_empty() {
                return Err("No symbol specified to locate".to_string());
            }
            let target_dir = args.get(1).map(|s| std::path::Path::new(s)).unwrap_or_else(|| std::path::Path::new("."));
            let matches = crate::symbols::locate_symbol_in_dir(target_dir, symbol.trim());
            if matches.is_empty() {
                Ok(format!("Symbol '{}' not found in {}", symbol, target_dir.display()))
            } else {
                let mut out = format!("Found {} definitions for '{}':\n", matches.len(), symbol);
                for m in matches {
                    out.push_str(&format!("• {} ({}) at {}:{}\n  `{}`\n", m.name, m.kind, m.file, m.line, m.preview));
                }
                Ok(out)
            }
        }
        "run_terminal_command" | "exec_command" | "run_command" => {
            let cmd_text = args.first().cloned().unwrap_or_default();
            if cmd_text.trim().is_empty() || cmd_text == "MISSING" {
                return Err("No command specified to execute.".to_string());
            }
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(async {
                    let mut noop = |_: serde_json::Value| {};
                    let cancel_fn = || false;
                    crate::terminal::run_monitored_command(&cmd_text, None, session_id, &mut noop, &cancel_fn).await
                })
            })
        }
        "manage_automation" => {
            crate::automations::manage_automation_tool(args, session_id)
        }
        name if name.starts_with("mcp:") => {
            Err("MCP tools require asynchronous execution via agent runtime".to_string())
        }
        other => Err(format!("unknown tool '{}'", other)),
    }
}
