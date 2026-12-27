//! Built-in **DAP (Decia AutoPilot)** backend.
//!
//! Gives the agent low-token textual awareness of the user's visible screen via the
//! OS Accessibility Tree (UI Automation on Windows, extensible to macOS AX / Linux AT-SPI2)
//! and restricts control strictly to **mouse and keyboard** actions.
//!
//! Key properties:
//! - No vision model or screenshots sent to the LLM.
//! - Privacy-first: password/secure fields are redacted at extraction time and
//!   blacklisted processes/titles are excluded before reaching the agent.
//! - Token-efficient: assigns compact ref IDs (`e1`, `e2`, ...) mapped to screen
//!   coordinates and emits structural diffs (`+`, `~`, `-`) across steps.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

/// Screen-space bounding box of a UI element in logical pixels.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

/// Normalized, cross-platform role of a UI element.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UiRole {
    Window,
    Pane,
    Group,
    Button,
    Link,
    Text,
    Input,
    PasswordInput,
    CheckBox,
    RadioButton,
    ComboBox,
    List,
    ListItem,
    Menu,
    MenuItem,
    Tab,
    TabItem,
    Table,
    Row,
    Cell,
    Toolbar,
    Image,
    ScrollBar,
    Other,
}

impl UiRole {
    pub fn short_label(&self) -> &'static str {
        match self {
            UiRole::Window => "win",
            UiRole::Pane => "pane",
            UiRole::Group => "grp",
            UiRole::Button => "btn",
            UiRole::Link => "link",
            UiRole::Text => "txt",
            UiRole::Input => "inp",
            UiRole::PasswordInput => "pwd",
            UiRole::CheckBox => "chk",
            UiRole::RadioButton => "rad",
            UiRole::ComboBox => "cmb",
            UiRole::List => "lst",
            UiRole::ListItem => "item",
            UiRole::Menu => "menu",
            UiRole::MenuItem => "mi",
            UiRole::Tab => "tabs",
            UiRole::TabItem => "tab",
            UiRole::Table => "tbl",
            UiRole::Row => "row",
            UiRole::Cell => "cell",
            UiRole::Toolbar => "tb",
            UiRole::Image => "img",
            UiRole::ScrollBar => "sb",
            UiRole::Other => "el",
        }
    }

    pub fn from_uia_type(raw: &str) -> Self {
        let lower = raw.trim().to_ascii_lowercase();
        match lower.as_str() {
            "window" => UiRole::Window,
            "pane" => UiRole::Pane,
            "group" => UiRole::Group,
            "button" | "splitbutton" => UiRole::Button,
            "hyperlink" => UiRole::Link,
            "text" => UiRole::Text,
            "edit" | "document" => UiRole::Input,
            "checkbox" => UiRole::CheckBox,
            "radiobutton" => UiRole::RadioButton,
            "combobox" => UiRole::ComboBox,
            "list" => UiRole::List,
            "listitem" | "treeitem" => UiRole::ListItem,
            "menu" | "menubar" => UiRole::Menu,
            "menuitem" => UiRole::MenuItem,
            "tab" => UiRole::Tab,
            "tabitem" => UiRole::TabItem,
            "table" | "datagrid" => UiRole::Table,
            "dataitem" => UiRole::Row,
            "toolbar" => UiRole::Toolbar,
            "image" => UiRole::Image,
            "scrollbar" => UiRole::ScrollBar,
            _ => UiRole::Other,
        }
    }

    pub fn is_interactive_role(&self) -> bool {
        matches!(
            self,
            UiRole::Button
                | UiRole::Link
                | UiRole::Input
                | UiRole::PasswordInput
                | UiRole::CheckBox
                | UiRole::RadioButton
                | UiRole::ComboBox
                | UiRole::ListItem
                | UiRole::MenuItem
                | UiRole::TabItem
        )
    }
}

/// Interactive and visibility flags for a UI element.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct UiState {
    pub visible: bool,
    pub enabled: bool,
    pub focused: bool,
    pub checked: Option<bool>,
    pub selected: bool,
    pub is_password: bool,
    pub interactive: bool,
}

/// A single normalized node in the Accessibility Tree.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct UiNode {
    pub id: String,
    pub role: UiRole,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Rect>,
    pub state: UiState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<UiNode>,
}

/// Lightweight summary of a visible top-level window.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    pub process_name: String,
    pub title: String,
    pub minimized: bool,
    pub active: bool,
    #[serde(default)]
    pub hwnd: isize,
}

/// Full filtered snapshot of the observed screen scope at a point in time.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct UiSnapshot {
    pub timestamp_ms: u64,
    pub scope: String,
    pub screen_w: i32,
    pub screen_h: i32,
    pub process_name: String,
    pub window_title: String,
    #[serde(default)]
    pub windows: Vec<WindowInfo>,
    pub root: UiNode,
}

/// Structural delta between two consecutive snapshots.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct UiDiff {
    pub window_changed: bool,
    pub process_name: String,
    pub window_title: String,
    pub added: Vec<UiNodeSummary>,
    pub removed_ids: Vec<String>,
    pub changed: Vec<UiNodeChange>,
}

/// Flattened, token-efficient summary of a single UI node.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct UiNodeSummary {
    pub id: String,
    pub role: UiRole,
    pub name: String,
    pub value: Option<String>,
    pub bounds: Option<Rect>,
    pub focused: bool,
    pub enabled: bool,
}

impl From<&UiNode> for UiNodeSummary {
    fn from(n: &UiNode) -> Self {
        Self {
            id: n.id.clone(),
            role: n.role.clone(),
            name: n.name.clone(),
            value: n.value.clone(),
            bounds: n.bounds.clone(),
            focused: n.state.focused,
            enabled: n.state.enabled,
        }
    }
}

/// A modified node entry in a [`UiDiff`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct UiNodeChange {
    pub id: String,
    pub role: UiRole,
    pub name: String,
    pub value: Option<String>,
    pub bounds: Option<Rect>,
    pub focused: bool,
    pub enabled: bool,
}

/// Target element resolution for mouse actions (by ref id or explicit coordinates).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct MouseTarget {
    pub id: Option<String>,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

/// Mouse and keyboard actions exposed by DAP.
///
/// The model is restricted strictly to mouse and keyboard input.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum DapAction {
    Move {
        #[serde(flatten)]
        target: MouseTarget,
    },
    Click {
        #[serde(flatten)]
        target: MouseTarget,
        #[serde(default)]
        button: Option<String>,
    },
    DoubleClick {
        #[serde(flatten)]
        target: MouseTarget,
    },
    Drag {
        from_x: i32,
        from_y: i32,
        to_x: i32,
        to_y: i32,
    },
    Scroll {
        #[serde(flatten)]
        target: MouseTarget,
        #[serde(default)]
        dy: i32,
        #[serde(default)]
        dx: i32,
        #[serde(default)]
        direction: Option<String>,
    },
    Type {
        text: String,
        #[serde(default)]
        press_enter: bool,
    },
    Key {
        key: String,
    },
    Hotkey {
        keys: String,
    },
    Wait {
        ms: u64,
    },
}

/// Privacy rules enforced before any node leaves the local backend.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PrivacyPolicy {
    pub blocked_processes: HashSet<String>,
    pub blocked_title_substrings: Vec<String>,
    pub redact_passwords: bool,
}

impl Default for PrivacyPolicy {
    fn default() -> Self {
        Self {
            blocked_processes: HashSet::new(),
            blocked_title_substrings: Vec::new(),
            redact_passwords: true,
        }
    }
}

impl PrivacyPolicy {
    pub fn is_window_blocked(&self, process_name: &str, window_title: &str) -> bool {
        let proc_lower = process_name.trim().to_ascii_lowercase();
        if self
            .blocked_processes
            .iter()
            .any(|p| p.trim().to_ascii_lowercase() == proc_lower)
        {
            return true;
        }
        let title_lower = window_title.to_ascii_lowercase();
        self.blocked_title_substrings
            .iter()
            .any(|s| !s.is_empty() && title_lower.contains(&s.to_ascii_lowercase()))
    }
}

/// Pruning rules to keep the serialized UI tree compact and low-token.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PruningConfig {
    pub max_depth: usize,
    pub max_nodes: usize,
    pub max_text_chars: usize,
    pub drop_invisible: bool,
    pub drop_empty_non_interactive: bool,
}

impl Default for PruningConfig {
    fn default() -> Self {
        Self {
            max_depth: 14,
            max_nodes: 240,
            max_text_chars: 220,
            drop_invisible: true,
            drop_empty_non_interactive: true,
        }
    }
}

/// Observation scope requested by the agent.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ObserveScope {
    Active,
    Desktop,
    Taskbar,
    All,
}

impl ObserveScope {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "desktop" => ObserveScope::Desktop,
            "taskbar" => ObserveScope::Taskbar,
            "all" | "screen" => ObserveScope::All,
            _ => ObserveScope::Active,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ObserveScope::Active => "active",
            ObserveScope::Desktop => "desktop",
            ObserveScope::Taskbar => "taskbar",
            ObserveScope::All => "all",
        }
    }
}

/// OS-specific Accessibility and Input backend contract.
pub trait AccessibilityProvider: Send + Sync {
    fn capture_scope(&self, scope: ObserveScope) -> Result<UiSnapshot, String>;
    fn capture_scope_target(&self, scope: ObserveScope, _target_hwnd: Option<isize>) -> Result<UiSnapshot, String> {
        self.capture_scope(scope)
    }
    fn foreground_window_title(&self) -> String;
    fn perform_mouse_move(&self, x: i32, y: i32) -> Result<(), String>;
    fn perform_mouse_click(&self, x: i32, y: i32, button: &str, count: u32) -> Result<(), String>;
    fn perform_mouse_drag(&self, from_x: i32, from_y: i32, to_x: i32, to_y: i32) -> Result<(), String>;
    fn perform_mouse_scroll(&self, x: Option<i32>, y: Option<i32>, dx: i32, dy: i32) -> Result<(), String>;
    fn perform_type_text(&self, text: &str) -> Result<(), String>;
    fn perform_key_combo(&self, combo: &str) -> Result<(), String>;
}

/// Stateful DAP observer managing privacy filtering, pruning, ref IDs, and diffing.
pub struct UiObserver {
    pub privacy: PrivacyPolicy,
    pub pruning: PruningConfig,
    last_snapshot: Option<UiSnapshot>,
    /// Maps compact ref IDs (`e1`, `e2`, ...) to their logical screen center `(x, y)`.
    ref_coords: HashMap<String, (i32, i32)>,
}

impl Default for UiObserver {
    fn default() -> Self {
        Self {
            privacy: PrivacyPolicy::default(),
            pruning: PruningConfig::default(),
            last_snapshot: None,
            ref_coords: HashMap::new(),
        }
    }
}

impl UiObserver {
    pub fn new(privacy: PrivacyPolicy, pruning: PruningConfig) -> Self {
        Self {
            privacy,
            pruning,
            last_snapshot: None,
            ref_coords: HashMap::new(),
        }
    }

    pub fn reset(&mut self) {
        self.last_snapshot = None;
        self.ref_coords.clear();
    }

    pub fn resolve_target(&self, target: &MouseTarget) -> Result<(i32, i32), String> {
        if let (Some(x), Some(y)) = (target.x, target.y) {
            return Ok((x, y));
        }
        if let Some(id) = target.id.as_deref() {
            let key = id.trim();
            if let Some(&(x, y)) = self.ref_coords.get(key) {
                return Ok((x, y));
            }
            let alt = key.trim_start_matches('#');
            if let Some(&(x, y)) = self.ref_coords.get(alt) {
                return Ok((x, y));
            }
            return Err(format!("unknown element id '{}'; call dap_observe first", key));
        }
        Err("missing mouse target: provide id (e.g. 'e3') or both x and y".to_string())
    }

    /// Filters and prunes a raw snapshot according to the active policy.
    /// Returns `None` if the active window is excluded by privacy rules.
    pub fn sanitize_snapshot(&self, snapshot: &UiSnapshot) -> Option<UiSnapshot> {
        if snapshot.scope == "active"
            && self
                .privacy
                .is_window_blocked(&snapshot.process_name, &snapshot.window_title)
        {
            return None;
        }
        let mut remaining = self.pruning.max_nodes;
        let root = self.prune_node(&snapshot.root, 0, &mut remaining)?;
        let windows = snapshot
            .windows
            .iter()
            .filter(|w| !self.privacy.is_window_blocked(&w.process_name, &w.title))
            .cloned()
            .collect();
        Some(UiSnapshot {
            timestamp_ms: snapshot.timestamp_ms,
            scope: snapshot.scope.clone(),
            screen_w: snapshot.screen_w,
            screen_h: snapshot.screen_h,
            process_name: snapshot.process_name.clone(),
            window_title: snapshot.window_title.clone(),
            windows,
            root,
        })
    }

    /// Processes a new snapshot, refreshes ref ID coordinates, and returns either
    /// a compact full snapshot or a compact diff against the previous snapshot.
    pub fn observe_snapshot(&mut self, raw: &UiSnapshot, force_full: bool) -> Result<String, String> {
        let clean = self
            .sanitize_snapshot(raw)
            .ok_or_else(|| "window_blocked_by_privacy_policy".to_string())?;

        // Only replace ref coordinates when the new snapshot actually contains elements,
        // so an empty observation does not invalidate valid refs from the previous step.
        if !clean.root.children.is_empty() {
            self.ref_coords.clear();
            index_node_coords(&clean.root, &mut self.ref_coords);
        }

        let out = match &self.last_snapshot {
            Some(prev) if !force_full && prev.scope == clean.scope => {
                let diff = compute_diff(prev, &clean);
                if diff.window_changed {
                    format_snapshot_compact(&clean)
                } else {
                    format_diff_compact(&diff)
                }
            }
            _ => format_snapshot_compact(&clean),
        };

        self.last_snapshot = Some(clean);
        Ok(out)
    }

    fn clip_text(&self, s: &str) -> String {
        let compact = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if compact.chars().count() <= self.pruning.max_text_chars {
            compact
        } else {
            let mut out: String = compact.chars().take(self.pruning.max_text_chars).collect();
            out.push_str("...");
            out
        }
    }

    fn prune_node(&self, node: &UiNode, depth: usize, remaining: &mut usize) -> Option<UiNode> {
        if *remaining == 0 || depth > self.pruning.max_depth {
            return None;
        }
        if self.pruning.drop_invisible && !node.state.visible {
            return None;
        }

        // Redact secure / password fields at extraction time.
        let is_secret = self.privacy.redact_passwords
            && (node.state.is_password || node.role == UiRole::PasswordInput);

        if is_secret {
            *remaining = remaining.saturating_sub(1);
            return Some(UiNode {
                id: node.id.clone(),
                role: UiRole::PasswordInput,
                name: "[REDACTED]".to_string(),
                value: None,
                bounds: node.bounds.clone(),
                state: node.state.clone(),
                children: Vec::new(),
            });
        }

        let mut kept_children = Vec::new();
        for child in &node.children {
            if *remaining == 0 {
                break;
            }
            if let Some(c) = self.prune_node(child, depth + 1, remaining) {
                kept_children.push(c);
            }
        }

        let name = self.clip_text(&node.name);
        let value = node.value.as_deref().map(|v| self.clip_text(v)).filter(|v| !v.is_empty());

        let is_empty = name.is_empty() && value.is_none();
        if self.pruning.drop_empty_non_interactive
            && depth > 0
            && is_empty
            && !node.state.interactive
            && kept_children.is_empty()
        {
            return None;
        }

        *remaining = remaining.saturating_sub(1);
        Some(UiNode {
            id: node.id.clone(),
            role: node.role.clone(),
            name,
            value,
            bounds: node.bounds.clone(),
            state: node.state.clone(),
            children: kept_children,
        })
    }
}

fn index_node_coords(node: &UiNode, map: &mut HashMap<String, (i32, i32)>) {
    if let Some(ref b) = node.bounds {
        if b.w > 0 && b.h > 0 {
            map.insert(node.id.clone(), b.center());
        }
    }
    for child in &node.children {
        index_node_coords(child, map);
    }
}

fn flatten_nodes<'a>(node: &'a UiNode, out: &mut HashMap<&'a str, &'a UiNode>) {
    out.insert(node.id.as_str(), node);
    for child in &node.children {
        flatten_nodes(child, out);
    }
}

/// Computes a structural delta between two sanitized snapshots.
pub fn compute_diff(prev: &UiSnapshot, curr: &UiSnapshot) -> UiDiff {
    let window_changed =
        prev.process_name != curr.process_name || prev.window_title != curr.window_title;

    let mut prev_map = HashMap::new();
    let mut curr_map = HashMap::new();
    flatten_nodes(&prev.root, &mut prev_map);
    flatten_nodes(&curr.root, &mut curr_map);

    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut removed_ids = Vec::new();

    for (id, node) in &curr_map {
        match prev_map.get(id) {
            None => added.push(UiNodeSummary::from(*node)),
            Some(old) => {
                let bounds_moved = match (&old.bounds, &node.bounds) {
                    (Some(a), Some(b)) => (a.x - b.x).abs() >= 4 || (a.y - b.y).abs() >= 4,
                    (None, None) => false,
                    _ => true,
                };
                if old.name != node.name
                    || old.value != node.value
                    || old.state.focused != node.state.focused
                    || old.state.enabled != node.state.enabled
                    || old.role != node.role
                    || bounds_moved
                {
                    changed.push(UiNodeChange {
                        id: node.id.clone(),
                        role: node.role.clone(),
                        name: node.name.clone(),
                        value: node.value.clone(),
                        bounds: node.bounds.clone(),
                        focused: node.state.focused,
                        enabled: node.state.enabled,
                    });
                }
            }
        }
    }

    for id in prev_map.keys() {
        if !curr_map.contains_key(id) {
            removed_ids.push((*id).to_string());
        }
    }

    added.sort_by(|a, b| a.id.cmp(&b.id));
    changed.sort_by(|a, b| a.id.cmp(&b.id));
    removed_ids.sort();

    UiDiff {
        window_changed,
        process_name: curr.process_name.clone(),
        window_title: curr.window_title.clone(),
        added,
        removed_ids,
        changed,
    }
}

/// Renders a full snapshot in a compact, line-oriented format for minimal token cost.
pub fn format_snapshot_compact(snapshot: &UiSnapshot) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "WIN scope={} proc={} title={:?} screen={}x{}\n",
        snapshot.scope, snapshot.process_name, snapshot.window_title, snapshot.screen_w, snapshot.screen_h
    ));
    if !snapshot.windows.is_empty() {
        let mut parts = Vec::new();
        for w in snapshot.windows.iter().take(12) {
            let tag = if w.active {
                "*"
            } else if w.minimized {
                "_"
            } else {
                ""
            };
            parts.push(format!("{}{}:{:?}", tag, w.process_name, w.title));
        }
        out.push_str(&format!("WINS {}\n", parts.join(" | ")));
    }
    write_node_compact(&snapshot.root, 0, &mut out);
    out
}

fn write_node_compact(node: &UiNode, depth: usize, out: &mut String) {
    // Emit flattened interactive/named nodes with minimal indentation to save tokens.
    let should_emit = depth == 0
        || !node.name.is_empty()
        || node.value.is_some()
        || node.state.interactive
        || node.state.focused;

    if should_emit {
        out.push_str(&format!("{} {}", node.id, node.role.short_label()));
        if !node.name.is_empty() {
            out.push_str(&format!(" {:?}", node.name));
        }
        if let Some(val) = &node.value {
            if !val.is_empty() && val != &node.name {
                out.push_str(&format!(" val={:?}", val));
            }
        }
        if let Some(ref b) = node.bounds {
            if b.w > 0 && b.h > 0 {
                let (cx, cy) = b.center();
                out.push_str(&format!(" @{},{}", cx, cy));
            }
        }
        if node.state.focused {
            out.push_str(" [foc]");
        }
        if !node.state.enabled {
            out.push_str(" [dis]");
        }
        if node.state.selected {
            out.push_str(" [sel]");
        }
        out.push('\n');
    }
    for child in &node.children {
        write_node_compact(child, depth + 1, out);
    }
}

/// Renders only the changed elements relative to the previous snapshot.
pub fn format_diff_compact(diff: &UiDiff) -> String {
    if diff.added.is_empty() && diff.removed_ids.is_empty() && diff.changed.is_empty() {
        return "DIFF empty (no UI change)\n".to_string();
    }
    let mut out = String::new();
    out.push_str(&format!(
        "DIFF proc={} title={:?}\n",
        diff.process_name, diff.window_title
    ));
    for n in &diff.added {
        out.push_str(&format!("+ {} {}", n.id, n.role.short_label()));
        if !n.name.is_empty() {
            out.push_str(&format!(" {:?}", n.name));
        }
        if let Some(val) = &n.value {
            if !val.is_empty() && val != &n.name {
                out.push_str(&format!(" val={:?}", val));
            }
        }
        if let Some(ref b) = n.bounds {
            if b.w > 0 && b.h > 0 {
                let (cx, cy) = b.center();
                out.push_str(&format!(" @{},{}", cx, cy));
            }
        }
        out.push('\n');
    }
    for n in &diff.changed {
        out.push_str(&format!("~ {} {}", n.id, n.role.short_label()));
        if !n.name.is_empty() {
            out.push_str(&format!(" {:?}", n.name));
        }
        if let Some(val) = &n.value {
            if !val.is_empty() && val != &n.name {
                out.push_str(&format!(" val={:?}", val));
            }
        }
        if let Some(ref b) = n.bounds {
            if b.w > 0 && b.h > 0 {
                let (cx, cy) = b.center();
                out.push_str(&format!(" @{},{}", cx, cy));
            }
        }
        if n.focused {
            out.push_str(" [foc]");
        }
        if !n.enabled {
            out.push_str(" [dis]");
        }
        out.push('\n');
    }
    for id in &diff.removed_ids {
        out.push_str(&format!("- {}\n", id));
    }
    out
}

// ============================================================================
// Global DAP runtime API (RAM-only multi-session coordinator + overlays)
// ============================================================================

use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::broadcast;

const DAP_CURSOR_PALETTE: &[&str] = &[
    "#3b82f6", // blue
    "#f59e0b", // amber
    "#10b981", // emerald
    "#ec4899", // pink
    "#a855f7", // purple
    "#06b6d4", // cyan
    "#f97316", // orange
    "#ef4444", // red
];

const MAX_DAP_SESSIONS: usize = 4;

#[derive(Clone, Debug)]
struct SavedWindowPlacement {
    hwnd: isize,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    was_maximized: bool,
}

#[derive(Clone, Debug)]
struct ZoneInfo {
    label: &'static str,
    rect: Rect,
    active_count: usize,
    actual_w: i32,
    actual_h: i32,
    non_resizable: bool,
    size_clamped: bool,
}

fn compute_zone_rect(work: &Rect, active_count: usize, rank: usize) -> (&'static str, Rect) {
    let half_w = work.w / 2;
    let half_h = work.h / 2;
    if active_count <= 2 {
        if rank == 0 {
            ("Left Half", Rect { x: work.x, y: work.y, w: half_w, h: work.h })
        } else {
            ("Right Half", Rect { x: work.x + half_w, y: work.y, w: work.w - half_w, h: work.h })
        }
    } else {
        match rank {
            0 => ("Top-Left", Rect { x: work.x, y: work.y, w: half_w, h: half_h }),
            1 => ("Top-Right", Rect { x: work.x + half_w, y: work.y, w: work.w - half_w, h: half_h }),
            2 => ("Bottom-Left", Rect { x: work.x, y: work.y + half_h, w: half_w, h: work.h - half_h }),
            _ => ("Bottom-Right", Rect { x: work.x + half_w, y: work.y + half_h, w: work.w - half_w, h: work.h - half_h }),
        }
    }
}

#[cfg(windows)]
mod win_tile {
    use super::{Rect, SavedWindowPlacement};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct WinPoint {
        x: i32,
        y: i32,
    }

    const SPI_GETWORKAREA: u32 = 0x0030;
    const GWL_STYLE: i32 = -16;
    const WS_THICKFRAME: i32 = 0x0004_0000;
    const SW_RESTORE: i32 = 9;
    const SW_SHOWMAXIMIZED: i32 = 3;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const GA_ROOT: u32 = 2;

    extern "system" {
        fn SystemParametersInfoW(ui_action: u32, ui_param: u32, pv_param: *mut WinRect, f_win_ini: u32) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn IsZoomed(hwnd: isize) -> i32;
        fn GetWindowLongW(hwnd: isize, n_index: i32) -> i32;
        fn GetWindowRect(hwnd: isize, lp_rect: *mut WinRect) -> i32;
        fn SetWindowPos(hwnd: isize, insert_after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn GetForegroundWindow() -> isize;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn WindowFromPoint(pt: WinPoint) -> isize;
        fn GetAncestor(hwnd: isize, ga_flags: u32) -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
        fn GetClassNameW(hwnd: isize, lp_class_name: *mut u16, n_max_count: i32) -> i32;
    }

    pub fn get_work_area() -> Rect {
        let mut r = WinRect::default();
        let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r, 0) };
        if ok != 0 && r.right > r.left && r.bottom > r.top {
            Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
        } else {
            Rect { x: 0, y: 0, w: 1920, h: 1040 }
        }
    }

    pub fn is_tileable_hwnd(hwnd: isize) -> bool {
        if hwnd == 0 {
            return false;
        }
        unsafe {
            if IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 {
                return false;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == std::process::id() {
                return false;
            }
            let mut cls_buf = [0u16; 64];
            let len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
            if len > 0 {
                let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
                if matches!(
                    cls.as_str(),
                    "Progman"
                        | "WorkerW"
                        | "Shell_TrayWnd"
                        | "Shell_SecondaryTrayWnd"
                        | "NotifyIconOverflowWindow"
                        | "Windows.UI.Core.CoreWindow"
                ) {
                    return false;
                }
            }
            let mut r = WinRect::default();
            if GetWindowRect(hwnd, &mut r) == 0 {
                return false;
            }
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            if w < 120 || h < 80 {
                return false;
            }
            true
        }
    }

    pub fn foreground_tileable_hwnd() -> Option<isize> {
        let hwnd = unsafe { GetForegroundWindow() };
        if is_tileable_hwnd(hwnd) { Some(hwnd) } else { None }
    }

    pub fn hwnd_at_point(x: i32, y: i32) -> Option<isize> {
        let raw = unsafe { WindowFromPoint(WinPoint { x, y }) };
        if raw == 0 {
            return None;
        }
        let root = unsafe { GetAncestor(raw, GA_ROOT) };
        let target = if root != 0 { root } else { raw };
        if is_tileable_hwnd(target) { Some(target) } else { None }
    }

    pub fn save_placement(hwnd: isize) -> Option<SavedWindowPlacement> {
        if !is_tileable_hwnd(hwnd) {
            return None;
        }
        let was_maximized = unsafe { IsZoomed(hwnd) != 0 };
        let mut r = WinRect::default();
        if unsafe { GetWindowRect(hwnd, &mut r) == 0 } {
            return None;
        }
        Some(SavedWindowPlacement {
            hwnd,
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
            was_maximized,
        })
    }

    /// Returns `(actual_w, actual_h, non_resizable, size_clamped)`.
    pub fn tile_hwnd_to_rect(hwnd: isize, target: &Rect, work: &Rect) -> (i32, i32, bool, bool) {
        if !is_tileable_hwnd(hwnd) {
            return (target.w, target.h, false, false);
        }
        unsafe {
            if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            let is_resizable = (style & WS_THICKFRAME) != 0;
            if !is_resizable {
                let mut cur = WinRect::default();
                GetWindowRect(hwnd, &mut cur);
                let cw = (cur.right - cur.left).max(1);
                let ch = (cur.bottom - cur.top).max(1);
                let max_x = (work.x + work.w - cw).max(work.x);
                let max_y = (work.y + work.h - ch).max(work.y);
                let nx = target.x.clamp(work.x, max_x);
                let ny = target.y.clamp(work.y, max_y);
                SetWindowPos(hwnd, 0, nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                return (cw, ch, true, false);
            }
            SetWindowPos(hwnd, 0, target.x, target.y, target.w, target.h, SWP_NOZORDER | SWP_NOACTIVATE);
            let mut after = WinRect::default();
            if GetWindowRect(hwnd, &mut after) != 0 {
                let aw = (after.right - after.left).max(1);
                let ah = (after.bottom - after.top).max(1);
                let clamped = aw > target.w + 12 || ah > target.h + 12;
                if clamped {
                    let max_x = (work.x + work.w - aw).max(work.x);
                    let max_y = (work.y + work.h - ah).max(work.y);
                    let nx = target.x.clamp(work.x, max_x);
                    let ny = target.y.clamp(work.y, max_y);
                    if nx != after.left || ny != after.top {
                        SetWindowPos(hwnd, 0, nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
                (aw, ah, false, clamped)
            } else {
                (target.w, target.h, false, false)
            }
        }
    }

    pub fn restore_placement(saved: &SavedWindowPlacement) {
        if saved.hwnd == 0 {
            return;
        }
        unsafe {
            if IsWindow(saved.hwnd) == 0 {
                return;
            }
            if saved.was_maximized {
                ShowWindow(saved.hwnd, SW_SHOWMAXIMIZED);
            } else {
                if IsZoomed(saved.hwnd) != 0 {
                    ShowWindow(saved.hwnd, SW_RESTORE);
                }
                let w = (saved.right - saved.left).max(120);
                let h = (saved.bottom - saved.top).max(80);
                SetWindowPos(saved.hwnd, 0, saved.left, saved.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }

    pub fn focus_hwnd(hwnd: isize) {
        if !is_tileable_hwnd(hwnd) {
            return;
        }
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
mod win_tile {
    use super::{Rect, SavedWindowPlacement};
    pub fn get_work_area() -> Rect { Rect { x: 0, y: 0, w: 1920, h: 1040 } }
    pub fn foreground_tileable_hwnd() -> Option<isize> { None }
    pub fn hwnd_at_point(_x: i32, _y: i32) -> Option<isize> { None }
    pub fn save_placement(_hwnd: isize) -> Option<SavedWindowPlacement> { None }
    pub fn tile_hwnd_to_rect(_hwnd: isize, target: &Rect, _work: &Rect) -> (i32, i32, bool, bool) {
        (target.w, target.h, false, false)
    }
    pub fn restore_placement(_saved: &SavedWindowPlacement) {}
    pub fn focus_hwnd(_hwnd: isize) {}
    pub fn is_tileable_hwnd(_hwnd: isize) -> bool { false }
}

#[derive(Clone, Debug)]
struct DapSessionEntry {
    session_id: String,
    session_name: String,
    color: String,
    cursor_x: i32,
    cursor_y: i32,
    action_cancel: std::sync::Arc<AtomicBool>,
    action_active: bool,
    last_active_seq: u64,
    slot: usize,
    bound_hwnd: Option<isize>,
    saved_placement: Option<SavedWindowPlacement>,
    last_tile_meta: Option<(i32, i32, bool, bool)>,
}

#[derive(Default)]
struct DapCoordinator {
    sessions: HashMap<String, DapSessionEntry>,
    slots: [Option<String>; MAX_DAP_SESSIONS],
    order_seq: u64,
    most_recent_sid: Option<String>,
    user_selected_target: Option<String>,
}

impl DapCoordinator {
    fn effective_target_sid(&self) -> Option<String> {
        if let Some(ref sel) = self.user_selected_target {
            if self.sessions.contains_key(sel) {
                return Some(sel.clone());
            }
        }
        self.most_recent_sid
            .as_ref()
            .filter(|id| self.sessions.contains_key(*id))
            .cloned()
            .or_else(|| {
                self.sessions
                    .values()
                    .max_by_key(|e| e.last_active_seq)
                    .map(|e| e.session_id.clone())
            })
    }
}

static SYNTHETIC_INPUT_ACTIVE: AtomicBool = AtomicBool::new(false);

struct SyntheticInputGuard;

impl SyntheticInputGuard {
    fn enter() -> Self {
        SYNTHETIC_INPUT_ACTIVE.store(true, Ordering::SeqCst);
        Self
    }
}

impl Drop for SyntheticInputGuard {
    fn drop(&mut self) {
        SYNTHETIC_INPUT_ACTIVE.store(false, Ordering::SeqCst);
    }
}

fn coordinator() -> &'static Mutex<DapCoordinator> {
    static C: OnceLock<Mutex<DapCoordinator>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(DapCoordinator::default()))
}

fn session_observers() -> &'static Mutex<HashMap<String, UiObserver>> {
    static OBS: OnceLock<Mutex<HashMap<String, UiObserver>>> = OnceLock::new();
    OBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn input_dispatch_lock() -> &'static Mutex<()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
}

fn event_tx() -> &'static broadcast::Sender<serde_json::Value> {
    static TX: OnceLock<broadcast::Sender<serde_json::Value>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, _rx) = broadcast::channel(128);
        tx
    })
}

pub fn subscribe_events() -> broadcast::Receiver<serde_json::Value> {
    event_tx().subscribe()
}

pub fn resolve_session_display_name(session_id: &str) -> String {
    if session_id.trim().is_empty() {
        return "Default".to_string();
    }
    crate::sessions::sessions_read_index()
        .into_iter()
        .find(|s| s.id == session_id)
        .map(|s| {
            let n = s.name.trim();
            if n.is_empty() { session_id.to_string() } else { n.to_string() }
        })
        .unwrap_or_else(|| session_id.to_string())
}

fn pick_distinct_color(sessions: &HashMap<String, DapSessionEntry>) -> String {
    for &c in DAP_CURSOR_PALETTE {
        if !sessions.values().any(|e| e.color == c) {
            return c.to_string();
        }
    }
    DAP_CURSOR_PALETTE[sessions.len() % DAP_CURSOR_PALETTE.len()].to_string()
}

fn current_state_payload(coord: &DapCoordinator) -> serde_json::Value {
    let settings = crate::storage::read_settings();
    let lang = settings.lang.clone().unwrap_or_else(|| "en".to_string());
    let theme = settings.theme.clone().unwrap_or_else(|| "dark".to_string());
    let mut list: Vec<&DapSessionEntry> = coord.sessions.values().collect();
    list.sort_by_key(|e| e.last_active_seq);
    let target_sid = coord.effective_target_sid();
    let sessions_json: Vec<serde_json::Value> = list
        .into_iter()
        .map(|e| {
            serde_json::json!({
                "session_id": e.session_id,
                "session_name": e.session_name,
                "color": e.color,
                "cursor_x": e.cursor_x,
                "cursor_y": e.cursor_y,
                "action_active": e.action_active,
                "is_target": target_sid.as_deref() == Some(e.session_id.as_str()),
            })
        })
        .collect();
    let active_count = coord.sessions.len();
    serde_json::json!({
        "ev": "dap_state",
        "active": active_count > 0,
        "count": active_count,
        "target_session_id": target_sid,
        "lang": lang,
        "theme": theme,
        "sessions": sessions_json,
    })
}

fn broadcast_state(coord: &DapCoordinator) {
    let _ = event_tx().send(current_state_payload(coord));
}

pub fn current_dap_status_json() -> serde_json::Value {
    if let Ok(coord) = coordinator().lock() {
        current_state_payload(&coord)
    } else {
        serde_json::json!({ "ev": "dap_state", "active": false, "count": 0, "sessions": [] })
    }
}

pub fn select_target_session(session_id: &str) -> bool {
    let sid = session_id.trim();
    if sid.is_empty() {
        return false;
    }
    if let Ok(mut coord) = coordinator().lock() {
        if coord.sessions.contains_key(sid) {
            coord.user_selected_target = Some(sid.to_string());
            broadcast_state(&coord);
            return true;
        }
    }
    false
}

static HOTKEY_WATCHER_RUNNING: AtomicBool = AtomicBool::new(false);

fn ensure_dap_hotkey_watcher() {
    if HOTKEY_WATCHER_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut action_latch = false;
        let mut working_latch = false;
        let mut lbtn_latch = false;
        let mut last_hovered_sid: Option<String> = None;
        loop {
            if !is_any_session_dap_active() {
                if last_hovered_sid.is_some() {
                    last_hovered_sid = None;
                    let _ = event_tx().send(serde_json::json!({
                        "ev": "dap_cursor_hover",
                        "session_id": serde_json::Value::Null,
                    }));
                }
                HOTKEY_WATCHER_RUNNING.store(false, Ordering::SeqCst);
                // Guard against race if a session entered right before store(false).
                if is_any_session_dap_active() && !HOTKEY_WATCHER_RUNNING.swap(true, Ordering::SeqCst) {
                    continue;
                }
                break;
            }
            #[cfg(windows)]
            {
                #[repr(C)]
                struct WinPoint {
                    x: i32,
                    y: i32,
                }
                extern "system" {
                    fn GetAsyncKeyState(v_key: i32) -> i16;
                    fn GetCursorPos(lp_point: *mut WinPoint) -> i32;
                }
                let (ctrl, alt, x_key, bs_key, lbtn) = unsafe {
                    (
                        GetAsyncKeyState(0x11) < 0,
                        GetAsyncKeyState(0x12) < 0,
                        GetAsyncKeyState(0x58) < 0, // 'X'
                        GetAsyncKeyState(0x08) < 0, // Backspace
                        GetAsyncKeyState(0x01) < 0, // Left mouse button
                    )
                };

                // Hover & click-to-select on DAP virtual cursors (ignoring synthetic DAP input).
                if !SYNTHETIC_INPUT_ACTIVE.load(Ordering::Relaxed) {
                    let mut pt = WinPoint { x: -9999, y: -9999 };
                    let got_pos = unsafe { GetCursorPos(&mut pt) != 0 };
                    let hovered = if got_pos {
                        coordinator().lock().ok().and_then(|coord| {
                            // Prefer the most recently active / target cursor when cursors overlap.
                            let mut list: Vec<&DapSessionEntry> = coord.sessions.values().collect();
                            list.sort_by_key(|e| std::cmp::Reverse(e.last_active_seq));
                            list.into_iter()
                                .find(|e| {
                                    e.cursor_x >= -20
                                        && e.cursor_y >= -20
                                        && pt.x >= e.cursor_x - 10
                                        && pt.x <= e.cursor_x + 30
                                        && pt.y >= e.cursor_y - 8
                                        && pt.y <= e.cursor_y + 32
                                })
                                .map(|e| e.session_id.clone())
                        })
                    } else {
                        None
                    };
                    if hovered != last_hovered_sid {
                        last_hovered_sid = hovered.clone();
                        let _ = event_tx().send(serde_json::json!({
                            "ev": "dap_cursor_hover",
                            "session_id": hovered,
                        }));
                    }
                    if lbtn {
                        if !lbtn_latch {
                            lbtn_latch = true;
                            if let Some(ref sid) = last_hovered_sid {
                                select_target_session(sid);
                            }
                        }
                    } else {
                        lbtn_latch = false;
                    }
                }

                // Cancel current DAP action: Ctrl + Alt + X
                if ctrl && alt && x_key {
                    if !action_latch {
                        action_latch = true;
                        let target = coordinator()
                            .lock()
                            .ok()
                            .and_then(|c| c.effective_target_sid());
                        if let Some(sid) = target {
                            cancel_session_dap_action(&sid);
                            let _ = event_tx().send(serde_json::json!({
                                "ev": "dap_action_cancelled",
                                "session_id": sid,
                            }));
                        }
                    }
                } else {
                    action_latch = false;
                }
                // Cancel full working run: Ctrl + Alt + Backspace
                if ctrl && alt && bs_key {
                    if !working_latch {
                        working_latch = true;
                        let target = coordinator()
                            .lock()
                            .ok()
                            .and_then(|c| c.effective_target_sid());
                        if let Some(sid) = target {
                            let _ = crate::access::cancel_session(&sid);
                            let _ = event_tx().send(serde_json::json!({
                                "ev": "dap_working_cancelled",
                                "session_id": sid,
                            }));
                            clear_session_dap_active(&sid);
                        }
                    }
                } else {
                    working_latch = false;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(35));
        }
    });
}

fn dap_limit_err() -> String {
    format!(
        "DAP limit reached: maximum {} concurrent DAP sessions are already active. Please call the finish tool now and tell the user to retry once one of the active DAP sessions finishes.",
        MAX_DAP_SESSIONS
    )
}

fn assign_free_slot(slots: &mut [Option<String>; MAX_DAP_SESSIONS], sid: &str) -> Option<usize> {
    if let Some(idx) = slots.iter().position(|s| s.as_deref() == Some(sid)) {
        return Some(idx);
    }
    if let Some(idx) = slots.iter().position(|s| s.is_none()) {
        slots[idx] = Some(sid.to_string());
        return Some(idx);
    }
    None
}

fn retile_active_sessions_if_multi() {
    let work = win_tile::get_work_area();
    let tasks: Vec<(String, isize, Rect)> = {
        let Ok(coord) = coordinator().lock() else { return; };
        let count = coord.sessions.len();
        if count < 2 {
            return;
        }
        let mut ordered: Vec<&DapSessionEntry> = coord.sessions.values().collect();
        ordered.sort_by_key(|e| e.slot);
        ordered
            .into_iter()
            .enumerate()
            .filter_map(|(rank, e)| {
                let hwnd = e.bound_hwnd?;
                let (_lbl, rect) = compute_zone_rect(&work, count, rank);
                Some((e.session_id.clone(), hwnd, rect))
            })
            .collect()
    };
    for (sid, hwnd, rect) in tasks {
        let meta = win_tile::tile_hwnd_to_rect(hwnd, &rect, &work);
        if let Ok(mut coord) = coordinator().lock() {
            if let Some(entry) = coord.sessions.get_mut(&sid) {
                if entry.bound_hwnd == Some(hwnd) {
                    entry.last_tile_meta = Some(meta);
                }
            }
        }
    }
}

fn hwnd_owner(hwnd: isize) -> Option<String> {
    if hwnd == 0 {
        return None;
    }
    let coord = coordinator().lock().ok()?;
    coord
        .sessions
        .values()
        .find(|e| e.bound_hwnd == Some(hwnd))
        .map(|e| e.session_id.clone())
}

fn is_hwnd_occupied_by_other(session_id: &str, hwnd: isize) -> bool {
    match hwnd_owner(hwnd) {
        Some(owner) => owner != session_id,
        None => false,
    }
}

fn get_session_bound_hwnd(session_id: &str) -> Option<isize> {
    let mut coord = coordinator().lock().ok()?;
    let entry = coord.sessions.get_mut(session_id)?;
    if let Some(hwnd) = entry.bound_hwnd {
        if win_tile::is_tileable_hwnd(hwnd) {
            return Some(hwnd);
        }
        // Auto-release dead, closed, or invisible/tiny windows (e.g. 1x1 explorer helper)
        // so the session never gets stuck returning `proc=unknown title=""`.
        entry.bound_hwnd = None;
        entry.saved_placement = None;
        entry.last_tile_meta = None;
    }
    None
}

fn release_session_bound_hwnd(session_id: &str) {
    if let Ok(mut coord) = coordinator().lock() {
        if let Some(entry) = coord.sessions.get_mut(session_id) {
            entry.bound_hwnd = None;
            entry.saved_placement = None;
            entry.last_tile_meta = None;
        }
    }
}

fn is_multi_dap_active() -> bool {
    coordinator()
        .lock()
        .ok()
        .map(|c| c.sessions.len() >= 2)
        .unwrap_or(false)
}

fn strip_taskbar_window_title(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Strip window/tab titles from taskbar & tray labels like:
    // "Firefox - 1 running window" -> "Firefox"
    // "Firefox - Secret Page Title" -> "Firefox"
    for sep in [" - ", " — ", " – "] {
        if let Some((head, _)) = trimmed.split_once(sep) {
            let h = head.trim();
            if !h.is_empty() {
                return h.to_string();
            }
        }
    }
    trimmed.to_string()
}

fn redact_taskbar_names_in_snapshot(snap: &mut UiSnapshot) {
    fn walk(node: &mut UiNode) {
        if !node.name.is_empty() {
            node.name = strip_taskbar_window_title(&node.name);
        }
        for c in &mut node.children {
            walk(c);
        }
    }
    walk(&mut snap.root);
}

fn bind_session_window(session_id: &str, hwnd: isize) -> Result<(), String> {
    if hwnd == 0 || !win_tile::is_tileable_hwnd(hwnd) {
        return Ok(());
    }
    let should_retile = {
        let Ok(mut coord) = coordinator().lock() else { return Ok(()); };
        if let Some(other) = coord
            .sessions
            .values()
            .find(|e| e.bound_hwnd == Some(hwnd) && e.session_id != session_id)
        {
            return Err(format!(
                "Blocked: this window is occupied by another DAP session ({}). Use dap_overview to pick a free window or open a new app.",
                other.session_id
            ));
        }
        let count = coord.sessions.len();
        let Some(entry) = coord.sessions.get_mut(session_id) else { return Ok(()); };
        if entry.bound_hwnd == Some(hwnd) {
            false
        } else if entry.bound_hwnd.map_or(false, win_tile::is_tileable_hwnd) {
            // Keep existing live bound window locked to this session so a stray click
            // can never steal or swap another app/window between concurrent DAP sessions.
            false
        } else {
            // Only overwrite saved placement if this window hasn't been bound before in this session.
            if entry.saved_placement.is_none() {
                entry.saved_placement = win_tile::save_placement(hwnd);
            }
            entry.bound_hwnd = Some(hwnd);
            entry.last_tile_meta = None;
            count >= 2
        }
    };
    if should_retile {
        retile_active_sessions_if_multi();
    }
    Ok(())
}

fn get_session_zone_info(session_id: &str) -> Option<ZoneInfo> {
    let work = win_tile::get_work_area();
    let coord = coordinator().lock().ok()?;
    let count = coord.sessions.len();
    if count < 2 {
        return None;
    }
    let mut ordered: Vec<&DapSessionEntry> = coord.sessions.values().collect();
    ordered.sort_by_key(|e| e.slot);
    let (rank, entry) = ordered
        .into_iter()
        .enumerate()
        .find(|(_, e)| e.session_id == session_id)?;
    let (label, rect) = compute_zone_rect(&work, count, rank);
    let (actual_w, actual_h, non_resizable, size_clamped) = entry
        .last_tile_meta
        .unwrap_or((rect.w, rect.h, false, false));
    Some(ZoneInfo {
        label,
        rect,
        active_count: count,
        actual_w,
        actual_h,
        non_resizable,
        size_clamped,
    })
}

fn format_zone_notice(session_id: &str) -> Option<String> {
    let z = get_session_zone_info(session_id)?;
    let mut note = String::new();
    if z.non_resizable {
        note = format!(" | note: non-resizable window ({}x{}) moved into zone", z.actual_w, z.actual_h);
    } else if z.size_clamped {
        note = format!(" | note: min-size clamped to {}x{}", z.actual_w, z.actual_h);
    }
    Some(format!(
        "[DAP Zone: {} ({},{})-({},{}) | {}/{} active — stay inside your zone{}]",
        z.label,
        z.rect.x,
        z.rect.y,
        z.rect.x + z.rect.w,
        z.rect.y + z.rect.h,
        z.active_count,
        MAX_DAP_SESSIONS,
        note
    ))
}

fn focus_session_window_if_multi(session_id: &str) {
    let target_hwnd = {
        let Ok(coord) = coordinator().lock() else { return; };
        if coord.sessions.len() < 2 {
            return;
        }
        coord.sessions.get(session_id).and_then(|e| e.bound_hwnd)
    };
    if let Some(hwnd) = target_hwnd {
        win_tile::focus_hwnd(hwnd);
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}

/// Attempts to mark a session as actively using DAP, enforcing `MAX_DAP_SESSIONS` (RAM-only).
pub fn try_mark_session_dap_active(session_id: &str) -> Result<(), String> {
    let sid = session_id.trim();
    if sid.is_empty() {
        return Ok(());
    }
    let display_name = resolve_session_display_name(sid);
    let mut newly_multi = false;
    {
        if let Ok(mut coord) = coordinator().lock() {
            coord.order_seq += 1;
            let seq = coord.order_seq;
            let is_new = !coord.sessions.contains_key(sid);
            if is_new {
                if coord.sessions.len() >= MAX_DAP_SESSIONS {
                    return Err(dap_limit_err());
                }
                let Some(slot) = assign_free_slot(&mut coord.slots, sid) else {
                    return Err(dap_limit_err());
                };
                let color = pick_distinct_color(&coord.sessions);
                let prev_count = coord.sessions.len();
                let fg_hwnd = win_tile::foreground_tileable_hwnd();
                let saved = fg_hwnd.and_then(win_tile::save_placement);
                coord.sessions.insert(
                    sid.to_string(),
                    DapSessionEntry {
                        session_id: sid.to_string(),
                        session_name: display_name,
                        color,
                        cursor_x: -100,
                        cursor_y: -100,
                        action_cancel: std::sync::Arc::new(AtomicBool::new(false)),
                        action_active: false,
                        last_active_seq: seq,
                        slot,
                        bound_hwnd: fg_hwnd,
                        saved_placement: saved,
                        last_tile_meta: None,
                    },
                );
                if prev_count >= 1 {
                    newly_multi = true;
                }
            } else if let Some(entry) = coord.sessions.get_mut(sid) {
                entry.session_name = display_name;
                entry.last_active_seq = seq;
            }
            coord.most_recent_sid = Some(sid.to_string());
            broadcast_state(&coord);
        }
    }
    ensure_dap_hotkey_watcher();
    if newly_multi {
        retile_active_sessions_if_multi();
    }
    Ok(())
}

/// Marks a session as actively using DAP in its current working turn (STRICTLY RAM-only).
pub fn mark_session_dap_active(session_id: &str) {
    let _ = try_mark_session_dap_active(session_id);
}

/// Clears active DAP status for a session when its working turn ends or is cancelled (RAM-only).
/// Automatically restores the session's original window placement if it was saved.
pub fn clear_session_dap_active(session_id: &str) {
    let sid = session_id.trim();
    if sid.is_empty() {
        return;
    }
    let mut to_restore: Option<SavedWindowPlacement> = None;
    let mut remaining_count = 0usize;
    if let Ok(mut coord) = coordinator().lock() {
        if let Some(removed) = coord.sessions.remove(sid) {
            removed.action_cancel.store(true, Ordering::SeqCst);
            to_restore = removed.saved_placement;
            for slot in coord.slots.iter_mut() {
                if slot.as_deref() == Some(sid) {
                    *slot = None;
                }
            }
            if coord.user_selected_target.as_deref() == Some(sid) {
                coord.user_selected_target = None;
            }
            if coord.most_recent_sid.as_deref() == Some(sid) {
                coord.most_recent_sid = coord
                    .sessions
                    .values()
                    .max_by_key(|e| e.last_active_seq)
                    .map(|e| e.session_id.clone());
            }
            remaining_count = coord.sessions.len();
            broadcast_state(&coord);
        }
    }
    if let Ok(mut map) = session_observers().lock() {
        map.remove(sid);
    }
    if let Some(saved) = to_restore {
        win_tile::restore_placement(&saved);
    }
    if remaining_count >= 2 {
        retile_active_sessions_if_multi();
    }
}

/// Requests cancellation of the currently executing DAP action for `session_id` only.
pub fn cancel_session_dap_action(session_id: &str) {
    let sid = session_id.trim();
    if sid.is_empty() {
        return;
    }
    if let Ok(coord) = coordinator().lock() {
        if let Some(entry) = coord.sessions.get(sid) {
            entry.action_cancel.store(true, Ordering::SeqCst);
        }
    }
}

fn begin_session_action(session_id: &str) -> Result<(String, std::sync::Arc<AtomicBool>), String> {
    let sid = session_id.trim();
    let key = if sid.is_empty() { "__default__" } else { sid };
    try_mark_session_dap_active(key)?;
    if let Ok(mut coord) = coordinator().lock() {
        coord.order_seq += 1;
        let seq = coord.order_seq;
        if let Some(entry) = coord.sessions.get_mut(key) {
            entry.action_cancel.store(false, Ordering::SeqCst);
            entry.action_active = true;
            entry.last_active_seq = seq;
            let color = entry.color.clone();
            let flag = entry.action_cancel.clone();
            coord.most_recent_sid = Some(key.to_string());
            broadcast_state(&coord);
            return Ok((color, flag));
        }
    }
    Ok((DAP_CURSOR_PALETTE[0].to_string(), std::sync::Arc::new(AtomicBool::new(false))))
}

fn finish_session_action(session_id: &str) {
    let sid = session_id.trim();
    let key = if sid.is_empty() { "__default__" } else { sid };
    if let Ok(mut coord) = coordinator().lock() {
        if let Some(entry) = coord.sessions.get_mut(key) {
            entry.action_active = false;
        }
    }
}

fn emit_cursor_event(session_id: &str, color: &str, x: i32, y: i32, is_click: bool) {
    let key = if session_id.trim().is_empty() { "__default__" } else { session_id.trim() };
    if let Ok(mut coord) = coordinator().lock() {
        if let Some(entry) = coord.sessions.get_mut(key) {
            entry.cursor_x = x;
            entry.cursor_y = y;
        }
    }
    let _ = event_tx().send(serde_json::json!({
        "ev": if is_click { "dap_cursor_click" } else { "dap_cursor_move" },
        "session_id": key,
        "color": color,
        "x": x,
        "y": y,
    }));
}

fn action_cancelled_err() -> String {
    "Action cancelled by user (توسط یوزر انجام این ابزار لغو شد)".to_string()
}

/// Returns whether the target session's current working turn is using DAP.
pub fn is_session_dap_active(session_id: &str) -> bool {
    let sid = session_id.trim();
    if sid.is_empty() {
        return false;
    }
    coordinator()
        .lock()
        .map(|coord| coord.sessions.contains_key(sid))
        .unwrap_or(false)
}

/// Returns whether any session currently has DAP active in its working turn.
pub fn is_any_session_dap_active() -> bool {
    coordinator()
        .lock()
        .map(|coord| !coord.sessions.is_empty())
        .unwrap_or(false)
}

pub fn active_dap_session_count() -> usize {
    coordinator()
        .lock()
        .map(|coord| coord.sessions.len())
        .unwrap_or(0)
}

pub fn emit_focus_session(session_id: &str) {
    let _ = event_tx().send(serde_json::json!({
        "ev": "focus_session",
        "session_id": session_id,
    }));
}

pub fn resolve_dap_fs_path_public(raw: &str, base_opt: Option<&str>) -> Option<String> {
    resolve_dap_fs_path(raw, base_opt)
        .ok()
        .map(|p| p.to_string_lossy().to_string())
}

fn current_provider() -> Box<dyn AccessibilityProvider> {
    #[cfg(windows)]
    {
        Box::new(windows_backend::WindowsDapProvider)
    }
    #[cfg(not(windows))]
    {
        Box::new(UnsupportedProvider)
    }
}

fn normalize_scroll_deltas(dx: i32, dy: i32, direction: Option<&str>) -> (i32, i32) {
    let norm_axis = |v: i32| -> i32 {
        if v.abs() > 20 {
            (v / 120).clamp(-12, 12).max(if v > 0 { 1 } else { -12 })
        } else {
            v.clamp(-20, 20)
        }
    };
    let mut ndx = norm_axis(dx);
    let mut ndy = norm_axis(dy);
    if let Some(dir) = direction.map(|s| s.trim().to_ascii_lowercase()) {
        let mag = if dy.abs() > 0 {
            if dy.abs() > 20 { (dy.abs() / 120).clamp(1, 12) } else { dy.abs().clamp(1, 20) }
        } else if dx.abs() > 0 {
            if dx.abs() > 20 { (dx.abs() / 120).clamp(1, 12) } else { dx.abs().clamp(1, 20) }
        } else {
            5
        };
        match dir.as_str() {
            "down" => { ndy = -mag; ndx = 0; }
            "up" => { ndy = mag; ndx = 0; }
            "right" => { ndx = mag; ndy = 0; }
            "left" => { ndx = -mag; ndy = 0; }
            _ => {}
        }
    } else if ndy == 0 && ndx == 0 {
        ndy = -5;
    }
    (ndx, ndy)
}

pub fn dap_observe(scope_raw: &str, force_full: bool) -> Result<String, String> {
    dap_observe_for_session("__default__", scope_raw, force_full)
}

pub fn dap_overview_for_session(session_id: &str, scope_raw: &str) -> Result<String, String> {
    let key = if session_id.trim().is_empty() { "__default__" } else { session_id.trim() };
    let (_color, cancel_flag) = begin_session_action(key)?;
    if cancel_flag.load(Ordering::Relaxed) {
        finish_session_action(key);
        return Err(action_cancelled_err());
    }
    let scope_norm = scope_raw.trim().to_ascii_lowercase();
    let capture_scope = match scope_norm.as_str() {
        "taskbar" => ObserveScope::Taskbar,
        "desktop" => ObserveScope::Desktop,
        "all" => ObserveScope::All,
        _ => ObserveScope::Taskbar,
    };
    let provider = current_provider();
    let res = provider.capture_scope_target(capture_scope, None).map(|mut raw| {
        let mut out = String::new();
        out.push_str(&format!("OVERVIEW scope={} screen={}x{}\n", if scope_norm.is_empty() { "windows" } else { &scope_norm }, raw.screen_w, raw.screen_h));
        if !raw.windows.is_empty() {
            out.push_str("APPS:\n");
            for w in raw.windows.iter().take(16) {
                let state = if w.minimized { "minimized" } else if w.active { "active" } else { "open" };
                let occ = match hwnd_owner(w.hwnd) {
                    Some(owner) if owner == key => " [mine]",
                    Some(_) => " [occupied by another DAP]",
                    None => "",
                };
                // Privacy: app/process name ONLY (no window/tab title in overview)
                out.push_str(&format!("- {} ({}){}\n", w.process_name, state, occ));
            }
        }
        if matches!(scope_norm.as_str(), "taskbar" | "desktop" | "all") {
            redact_taskbar_names_in_snapshot(&mut raw);
            let mut map = session_observers().lock().ok();
            if let Some(ref mut m) = map {
                let obs = m.entry(key.to_string()).or_default();
                if let Ok(formatted) = obs.observe_snapshot(&raw, true) {
                    // Strip WINS line (already rendered above without titles) and WIN header title
                    for line in formatted.lines() {
                        if line.starts_with("WINS ") {
                            continue;
                        }
                        if line.starts_with("WIN ") {
                            continue;
                        }
                        out.push_str(line);
                        out.push('\n');
                    }
                }
            }
        }
        out
    });
    finish_session_action(key);
    res.map(|mut txt| {
        if let Some(zone_line) = format_zone_notice(key) {
            txt.push_str(&zone_line);
            txt.push('\n');
        }
        txt
    })
}

/// Captures the requested scope for a specific session, applies privacy & pruning,
/// and returns compact text or diff.
pub fn dap_observe_for_session(session_id: &str, scope_raw: &str, force_full: bool) -> Result<String, String> {
    let key = if session_id.trim().is_empty() { "__default__" } else { session_id.trim() };
    let (_color, cancel_flag) = begin_session_action(key)?;
    if cancel_flag.load(Ordering::Relaxed) {
        finish_session_action(key);
        return Err(action_cancelled_err());
    }
    let scope = ObserveScope::from_str_lossy(scope_raw);
    let my_bound = get_session_bound_hwnd(key);
    let target_hwnd = if scope == ObserveScope::Active {
        my_bound
    } else {
        None
    };

    // If this session has no bound window yet and asks for `active`, refuse to hijack another DAP's window.
    if scope == ObserveScope::Active && my_bound.is_none() {
        if let Some(fg) = win_tile::foreground_tileable_hwnd() {
            if is_hwnd_occupied_by_other(key, fg) {
                finish_session_action(key);
                return Err("Active window is occupied by another DAP session. Call dap_overview to pick a free app or launch a new window.".to_string());
            }
        }
    }

    let provider = current_provider();
    let res = provider.capture_scope_target(scope, target_hwnd).and_then(|mut raw| {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(action_cancelled_err());
        }
        // If bound window suddenly returned empty/unknown (closed or invalid), release it
        // and fall back once to the current unoccupied foreground window.
        if scope == ObserveScope::Active && target_hwnd.is_some()
            && (raw.process_name == "unknown" || raw.root.children.is_empty())
        {
            release_session_bound_hwnd(key);
            if let Some(fg) = win_tile::foreground_tileable_hwnd() {
                if !is_hwnd_occupied_by_other(key, fg) {
                    if let Ok(fallback_raw) = provider.capture_scope_target(ObserveScope::Active, Some(fg)) {
                        if fallback_raw.process_name != "unknown" && !fallback_raw.root.children.is_empty() {
                            raw = fallback_raw;
                            let _ = bind_session_window(key, fg);
                        }
                    }
                }
            }
        }
        // Privacy & isolation:
        // - In focused `active` mode with a bound window, drop other windows list completely.
        // - In taskbar/desktop/all scopes, strip titles from other windows and taskbar/tray labels.
        if scope == ObserveScope::Active && target_hwnd.is_some() {
            raw.windows.clear();
        } else {
            raw.windows.retain(|w| !is_hwnd_occupied_by_other(key, w.hwnd));
            for w in &mut raw.windows {
                w.title.clear();
            }
            if matches!(scope, ObserveScope::Taskbar | ObserveScope::All) {
                redact_taskbar_names_in_snapshot(&mut raw);
            }
        }
        let mut map = session_observers()
            .lock()
            .map_err(|_| "dap observer lock poisoned".to_string())?;
        let obs = map.entry(key.to_string()).or_default();
        obs.observe_snapshot(&raw, force_full)
    });
    if res.is_ok() && scope == ObserveScope::Active && my_bound.is_none() {
        if let Some(hwnd) = win_tile::foreground_tileable_hwnd() {
            let _ = bind_session_window(key, hwnd);
        }
    }
    finish_session_action(key);
    res.map(|mut txt| {
        if let Some(zone_line) = format_zone_notice(key) {
            txt.push('\n');
            txt.push_str(&zone_line);
        }
        txt
    })
}

pub fn dap_act(action: &DapAction) -> Result<String, String> {
    dap_act_for_session("__default__", action)
}

/// Executes a single mouse or keyboard action via DAP using a virtual colored cursor per session.
pub fn dap_act_for_session(session_id: &str, action: &DapAction) -> Result<String, String> {
    let key = if session_id.trim().is_empty() { "__default__" } else { session_id.trim() };
    let (color, cancel_flag) = begin_session_action(key)?;
    let res = execute_dap_act_inner(key, &color, &cancel_flag, action);
    finish_session_action(key);
    res.map(|mut txt| {
        if let Some(zone_line) = format_zone_notice(key) {
            txt.push_str(" | ");
            txt.push_str(&zone_line);
        }
        txt
    })
}

fn execute_dap_act_inner(
    session_key: &str,
    color: &str,
    cancel_flag: &AtomicBool,
    action: &DapAction,
) -> Result<String, String> {
    if cancel_flag.load(Ordering::Relaxed) {
        return Err(action_cancelled_err());
    }
    let provider = current_provider();
    let resolve = |target: &MouseTarget| -> Result<(i32, i32), String> {
        let map = session_observers()
            .lock()
            .map_err(|_| "dap observer lock poisoned".to_string())?;
        let obs = map
            .get(session_key)
            .ok_or_else(|| "no snapshot yet; call dap_observe first".to_string())?;
        obs.resolve_target(target)
    };

    let status = match action {
        DapAction::Move { target } => {
            let (x, y) = resolve(target)?;
            emit_cursor_event(session_key, color, x, y, false);
            format!("OK move @{},{}", x, y)
        }
        DapAction::Click { target, button } => {
            let (x, y) = resolve(target)?;
            let btn = button.as_deref().unwrap_or("left");
            emit_cursor_event(session_key, color, x, y, true);
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(action_cancelled_err());
            }
            let _g = input_dispatch_lock().lock().map_err(|_| "input lock poisoned".to_string())?;
            let _syn = SyntheticInputGuard::enter();
            if let Some(hwnd) = win_tile::hwnd_at_point(x, y) {
                bind_session_window(session_key, hwnd)?;
            }
            provider.perform_mouse_click(x, y, btn, 1)?;
            format!("OK click({}) @{},{}", btn, x, y)
        }
        DapAction::DoubleClick { target } => {
            let (x, y) = resolve(target)?;
            emit_cursor_event(session_key, color, x, y, true);
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(action_cancelled_err());
            }
            let _g = input_dispatch_lock().lock().map_err(|_| "input lock poisoned".to_string())?;
            let _syn = SyntheticInputGuard::enter();
            if let Some(hwnd) = win_tile::hwnd_at_point(x, y) {
                bind_session_window(session_key, hwnd)?;
            }
            provider.perform_mouse_click(x, y, "left", 2)?;
            format!("OK double_click @{},{}", x, y)
        }
        DapAction::Drag { from_x, from_y, to_x, to_y } => {
            emit_cursor_event(session_key, color, *from_x, *from_y, false);
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(action_cancelled_err());
            }
            let _g = input_dispatch_lock().lock().map_err(|_| "input lock poisoned".to_string())?;
            let _syn = SyntheticInputGuard::enter();
            if let Some(hwnd) = win_tile::hwnd_at_point(*from_x, *from_y) {
                if is_hwnd_occupied_by_other(session_key, hwnd) {
                    return Err("Blocked: drag start window is occupied by another DAP session.".to_string());
                }
            }
            if let Some(hwnd) = win_tile::hwnd_at_point(*to_x, *to_y) {
                if is_hwnd_occupied_by_other(session_key, hwnd) {
                    return Err("Blocked: drag target window is occupied by another DAP session.".to_string());
                }
            }
            emit_cursor_event(session_key, color, *to_x, *to_y, true);
            provider.perform_mouse_drag(*from_x, *from_y, *to_x, *to_y)?;
            format!("OK drag @{},{} -> @{},{}", from_x, from_y, to_x, to_y)
        }
        DapAction::Scroll { target, dy, dx, direction } => {
            let coords = if target.id.is_some() || (target.x.is_some() && target.y.is_some()) {
                Some(resolve(target)?)
            } else {
                None
            };
            let (x, y) = match coords {
                Some((cx, cy)) => {
                    emit_cursor_event(session_key, color, cx, cy, false);
                    (Some(cx), Some(cy))
                }
                None => (None, None),
            };
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(action_cancelled_err());
            }
            let (dx_val, dy_val) = normalize_scroll_deltas(*dx, *dy, direction.as_deref());
            let _g = input_dispatch_lock().lock().map_err(|_| "input lock poisoned".to_string())?;
            let _syn = SyntheticInputGuard::enter();
            provider.perform_mouse_scroll(x, y, dx_val, dy_val)?;
            format!("OK scroll dx={} dy={}", dx_val, dy_val)
        }
        DapAction::Type { text, press_enter } => {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(action_cancelled_err());
            }
            let _g = input_dispatch_lock().lock().map_err(|_| "input lock poisoned".to_string())?;
            focus_session_window_if_multi(session_key);
            provider.perform_type_text(text)?;
            if *press_enter {
                provider.perform_key_combo("enter")?;
            }
            format!("OK type ({} chars){}", text.chars().count(), if *press_enter { " + enter" } else { "" })
        }
        DapAction::Key { key } => {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(action_cancelled_err());
            }
            let _g = input_dispatch_lock().lock().map_err(|_| "input lock poisoned".to_string())?;
            focus_session_window_if_multi(session_key);
            provider.perform_key_combo(key)?;
            format!("OK key {}", key)
        }
        DapAction::Hotkey { keys } => {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(action_cancelled_err());
            }
            let kl = keys.trim().to_ascii_lowercase().replace(' ', "");
            if is_multi_dap_active()
                && matches!(
                    kl.as_str(),
                    "win+d" | "super+d" | "meta+d" | "lwin+d" | "win+m" | "super+m" | "meta+m" | "alt+tab" | "alt+shift+tab"
                )
            {
                return Err("Blocked: Win+D / Win+M / Alt+Tab are disabled while multiple DAP sessions are active so other sessions' windows are not disturbed. Use dap_overview or dap_fs.".to_string());
            }
            let _g = input_dispatch_lock().lock().map_err(|_| "input lock poisoned".to_string())?;
            focus_session_window_if_multi(session_key);
            provider.perform_key_combo(keys)?;
            format!("OK hotkey {}", keys)
        }
        DapAction::Wait { ms } => {
            let clamped = (*ms).min(5000);
            let mut remaining = clamped;
            while remaining > 0 {
                if cancel_flag.load(Ordering::Relaxed) {
                    return Err(action_cancelled_err());
                }
                let step = remaining.min(50);
                std::thread::sleep(std::time::Duration::from_millis(step));
                remaining -= step;
            }
            format!("OK wait {}ms", clamped)
        }
    };

    let fg = provider.foreground_window_title();
    if fg.is_empty() {
        Ok(status)
    } else {
        Ok(format!("{} | fg={:?}", status, fg))
    }
}

/// Resets cached snapshot and element refs for all sessions.
fn dap_user_dir(base: &str) -> Option<std::path::PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)?;
    match base.trim().to_ascii_lowercase().as_str() {
        "home" | "~" => Some(home),
        "desktop" => Some(home.join("Desktop")),
        "documents" | "docs" => Some(home.join("Documents")),
        "downloads" => Some(home.join("Downloads")),
        "pictures" | "pics" => Some(home.join("Pictures")),
        "music" => Some(home.join("Music")),
        "videos" => Some(home.join("Videos")),
        _ => None,
    }
}

fn resolve_dap_fs_path(raw: &str, base_opt: Option<&str>) -> Result<std::path::PathBuf, String> {
    let p_str = raw.trim();
    if p_str.is_empty() {
        return Err("path is required".to_string());
    }
    if let Some(b) = base_opt.filter(|s| !s.trim().is_empty()) {
        let base_dir = dap_user_dir(b).ok_or_else(|| format!("unknown base '{}'", b))?;
        return Ok(base_dir.join(p_str.trim_start_matches(['/', '\\'])));
    }
    let lower = p_str.replace('\\', "/");
    for prefix in ["desktop", "documents", "docs", "downloads", "pictures", "pics", "music", "videos", "home"] {
        if lower.eq_ignore_ascii_case(prefix) {
            if let Some(d) = dap_user_dir(prefix) {
                return Ok(d);
            }
        }
        let with_slash = format!("{}/", prefix);
        if lower.len() > with_slash.len() && lower[..with_slash.len()].eq_ignore_ascii_case(&with_slash) {
            if let Some(d) = dap_user_dir(prefix) {
                return Ok(d.join(&lower[with_slash.len()..]));
            }
        }
    }
    if let Some(rest) = lower.strip_prefix("~/") {
        if let Some(h) = dap_user_dir("home") {
            return Ok(h.join(rest));
        }
    }
    Ok(std::path::PathBuf::from(p_str))
}

/// Moves a file or directory to the OS Recycle Bin / Trash (NEVER permanently deletes).
fn move_to_os_trash(path: &std::path::Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("not found: {}", path.display()));
    }
    let is_dir = path.is_dir();

    #[cfg(windows)]
    {
        let escaped = path.to_string_lossy().replace('\'', "''");
        let ps = if is_dir {
            format!(
                "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory('{}', 'OnlyErrorDialogs', 'SendToRecycleBin')",
                escaped
            )
        } else {
            format!(
                "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile('{}', 'OnlyErrorDialogs', 'SendToRecycleBin')",
                escaped
            )
        };
        let mut cmd = std::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        apply_hidden_window(&mut cmd);
        let out = cmd.output().map_err(|e| format!("trash failed: {}", e))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("Recycle Bin move failed: {}", err));
        }
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        let escaped = path.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!("tell application \"Finder\" to delete POSIX file \"{}\"", escaped);
        let out = std::process::Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("trash failed: {}", e))?;
        if !out.status.success() {
            return Err(format!("Trash move failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        return Ok(());
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = is_dir;
        if let Ok(out) = std::process::Command::new("gio").args(["trash", "--"]).arg(path).output() {
            if out.status.success() {
                return Ok(());
            }
        }
        // Fallback: freedesktop Trash (~/.local/share/Trash)
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .ok_or_else(|| "HOME not set".to_string())?;
        let trash_files = home.join(".local/share/Trash/files");
        let trash_info = home.join(".local/share/Trash/info");
        std::fs::create_dir_all(&trash_files).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&trash_info).map_err(|e| e.to_string())?;
        let base_name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "item".to_string());
        let mut dest_name = base_name.clone();
        let mut n = 1usize;
        while trash_files.join(&dest_name).exists() {
            dest_name = format!("{}.{}", base_name, n);
            n += 1;
        }
        let dest = trash_files.join(&dest_name);
        std::fs::rename(path, &dest).map_err(|e| format!("Trash move failed: {}", e))?;
        let info_content = format!(
            "[Trash Info]\nPath={}\nDeletionDate=2026-01-01T00:00:00\n",
            path.to_string_lossy()
        );
        let _ = std::fs::write(trash_info.join(format!("{}.trashinfo", dest_name)), info_content);
        Ok(())
    }
}

fn open_path_with_os(path: &std::path::Path, is_dir: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        if is_dir {
            let mut cmd = std::process::Command::new("explorer.exe");
            cmd.arg(path)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            apply_hidden_window(&mut cmd);
            cmd.spawn().map_err(|e| format!("failed to open folder: {}", e))?;
        } else {
            let mut cmd = std::process::Command::new("cmd");
            cmd.args(["/C", "start", "", &path.to_string_lossy()])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            apply_hidden_window(&mut cmd);
            cmd.spawn().map_err(|e| format!("failed to open file: {}", e))?;
        }
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        let _ = is_dir;
        std::process::Command::new("open")
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to open path: {}", e))?;
        return Ok(());
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = is_dir;
        std::process::Command::new("xdg-open")
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to open path: {}", e))?;
        Ok(())
    }
}

/// Cross-platform headless filesystem helper for DAP (fast & verified).
/// Deletion is ALWAYS safe (moves to OS Recycle Bin / Trash).
pub fn dap_fs(args: &serde_json::Value) -> Result<String, String> {
    dap_fs_for_session("__default__", args)
}

pub fn dap_fs_for_session(session_id: &str, args: &serde_json::Value) -> Result<String, String> {
    let key = if session_id.trim().is_empty() { "__default__" } else { session_id.trim() };
    let action = args
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
    let base_opt = args.get("base").and_then(|v| v.as_str());
    let path = resolve_dap_fs_path(raw_path, base_opt)?;

    match action.as_str() {
        "open" => {
            if !path.exists() {
                return Err(format!("open failed: path does not exist: {}", path.display()));
            }
            let is_dir = path.is_dir();
            let kind = if is_dir { "dir" } else { "file" };
            let prev_fg = win_tile::foreground_tileable_hwnd();
            let _ = try_mark_session_dap_active(key);
            open_path_with_os(&path, is_dir)?;

            // Wait briefly for the newly opened window to appear, then auto-bind & auto-snap
            // it to this session's zone when multiple DAP sessions are active.
            let mut bound_now = false;
            for _ in 0..12 {
                std::thread::sleep(std::time::Duration::from_millis(120));
                if let Some(fg) = win_tile::foreground_tileable_hwnd() {
                    if Some(fg) != prev_fg && !is_hwnd_occupied_by_other(key, fg) {
                        release_session_bound_hwnd(key);
                        if bind_session_window(key, fg).is_ok() {
                            bound_now = true;
                            if is_multi_dap_active() {
                                retile_active_sessions_if_multi();
                            }
                            break;
                        }
                    }
                }
            }

            let fg_title = if bound_now {
                current_provider().foreground_window_title()
            } else {
                String::new()
            };
            let mut msg = format!(
                "OK open verified: kind={} path={} ({})",
                kind,
                path.display(),
                if is_dir { "folder opened in file manager" } else { "file opened with default app" }
            );
            if !fg_title.is_empty() {
                msg.push_str(&format!(" | window={:?}", fg_title));
            }
            if bound_now {
                if let Some(zone_line) = format_zone_notice(key) {
                    msg.push_str(" | ");
                    msg.push_str(&zone_line);
                }
            }
            Ok(msg)
        }
        "mkdir" => {
            std::fs::create_dir_all(&path)
                .map_err(|e| format!("mkdir failed for '{}': {}", path.display(), e))?;
            if path.is_dir() {
                Ok(format!("OK mkdir verified: {} (already created on disk — do not open File Explorer unless explicitly asked)", path.display()))
            } else {
                Err(format!("mkdir verification failed: {}", path.display()))
            }
        }
        "write_file" => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("parent mkdir failed: {}", e))?;
                }
            }
            let is_new = !path.exists();
            let old_content = if is_new {
                String::new()
            } else {
                std::fs::read_to_string(&path).unwrap_or_default()
            };
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
            std::fs::write(&path, content.as_bytes())
                .map_err(|e| format!("write_file failed for '{}': {}", path.display(), e))?;
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let path_display = path.display().to_string();
            let diff_note = if is_new {
                let norm = content.replace("\r\n", "\n");
                let raw_lines: Vec<&str> = if norm.is_empty() {
                    Vec::new()
                } else {
                    norm.split('\n').collect()
                };
                let added_count = raw_lines.len();
                let diff_lines: Vec<crate::tools::DiffLine> = raw_lines
                    .into_iter()
                    .enumerate()
                    .map(|(idx, line)| crate::tools::DiffLine {
                        kind: "add".to_string(),
                        old_num: None,
                        new_num: Some(idx + 1),
                        text: line.to_string(),
                    })
                    .collect();
                let fname = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| path_display.clone());
                let turn_ts = crate::sessions::now_ms();
                let safe_base: String = fname
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                let diff_id = format!("diff_{}_{}", turn_ts, safe_base);
                let payload = crate::tools::FileDiffPayload {
                    diff_id: diff_id.clone(),
                    session_id: session_id.to_string(),
                    file_path: path_display.clone(),
                    file_name: fname,
                    added: added_count,
                    removed: 0,
                    lines: diff_lines,
                    scroll_to_line: 1,
                    ts: turn_ts,
                    applied: true,
                    pending_content: None,
                };
                if let Ok(val) = serde_json::to_value(&payload) {
                    crate::sessions::save_diff_payload(&val);
                }
                format!("\ncreated '{}' (new file, +{}, diff_id:{})", path_display, added_count, diff_id)
            } else if let Some(summary) = crate::tools::record_expert_cumulative_diff(&path_display, &old_content, content, session_id) {
                format!("\n{}", summary)
            } else {
                String::new()
            };
            Ok(format!("OK write_file verified: {} ({} bytes){}", path_display, size, diff_note))
        }
        "exists" => {
            if path.exists() {
                let meta = std::fs::metadata(&path).ok();
                let kind = if path.is_dir() { "dir" } else { "file" };
                let size = meta.map(|m| m.len()).unwrap_or(0);
                Ok(format!("EXISTS type={} size={} path={}", kind, size, path.display()))
            } else {
                Ok(format!("NOT_FOUND path={}", path.display()))
            }
        }
        "list" => {
            let rd = std::fs::read_dir(&path)
                .map_err(|e| format!("list failed for '{}': {}", path.display(), e))?;
            let mut items = Vec::new();
            for entry in rd.flatten().take(120) {
                let name = entry.file_name().to_string_lossy().to_string();
                let meta = entry.metadata().ok();
                if meta.as_ref().map_or(false, |m| m.is_dir()) {
                    items.push(format!("[dir] {}", name));
                } else {
                    let sz = meta.map(|m| m.len()).unwrap_or(0);
                    items.push(format!("[file {}B] {}", sz, name));
                }
            }
            items.sort();
            Ok(format!("LIST {} ({} items)\n{}", path.display(), items.len(), items.join("\n")))
        }
        "rename" | "move" => {
            let to_raw = args.get("to").and_then(|v| v.as_str()).unwrap_or("");
            if to_raw.trim().is_empty() {
                return Err("'to' path is required for rename/move".to_string());
            }
            let dest = resolve_dap_fs_path(to_raw, base_opt)?;
            if let Some(parent) = dest.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).ok();
                }
            }
            std::fs::rename(&path, &dest)
                .map_err(|e| format!("{} failed: {}", action, e))?;
            Ok(format!("OK {} verified: {} -> {}", action, path.display(), dest.display()))
        }
        "search" => {
            // Headless (no overlay): recursive name/ext search under `path`
            let query = args
                .get("query")
                .or_else(|| args.get("content"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if query.is_empty() {
                return Err("'query' is required for search".to_string());
            }
            fn walk_search(dir: &std::path::Path, q: &str, depth: usize, out: &mut Vec<String>) {
                if depth > 4 || out.len() >= 40 {
                    return;
                }
                let Ok(rd) = std::fs::read_dir(dir) else { return; };
                for entry in rd.flatten() {
                    if out.len() >= 40 {
                        return;
                    }
                    let p = entry.path();
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.to_ascii_lowercase().contains(q) {
                        let kind = if p.is_dir() { "dir" } else { "file" };
                        out.push(format!("[{}] {}", kind, p.display()));
                    }
                    if p.is_dir() && !name.starts_with('.') {
                        walk_search(&p, q, depth + 1, out);
                    }
                }
            }
            let mut hits = Vec::new();
            walk_search(&path, &query, 0, &mut hits);
            if hits.is_empty() {
                Ok(format!("SEARCH '{}' in {}: 0 matches", query, path.display()))
            } else {
                Ok(format!("SEARCH '{}' in {} ({} hits)\n{}", query, path.display(), hits.len(), hits.join("\n")))
            }
        }
        "read_text" => {
            // Headless (no overlay): bounded text read (gated by access_gate + sandbox!)
            if !path.is_file() {
                return Err(format!("read_text failed: not a file: {}", path.display()));
            }
            let raw = std::fs::read_to_string(&path)
                .map_err(|e| format!("read_text failed for '{}': {}", path.display(), e))?;
            let max_chars = 6000usize;
            let total = raw.chars().count();
            let snippet: String = raw.chars().take(max_chars).collect();
            let tail = if total > max_chars { format!("\n...[truncated {} chars]", total - max_chars) } else { String::new() };
            Ok(format!("READ {} ({} chars)\n{}{}", path.display(), total, snippet, tail))
        }
        "copy" => {
            // Headless (no overlay): copy file or directory
            let to_raw = args.get("to").and_then(|v| v.as_str()).unwrap_or("");
            if to_raw.trim().is_empty() {
                return Err("'to' path is required for copy".to_string());
            }
            let dest = resolve_dap_fs_path(to_raw, base_opt)?;
            fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<u64> {
                std::fs::create_dir_all(dst)?;
                let mut total = 0u64;
                for entry in std::fs::read_dir(src)? {
                    let entry = entry?;
                    let sp = entry.path();
                    let dp = dst.join(entry.file_name());
                    if sp.is_dir() {
                        total += copy_dir_recursive(&sp, &dp)?;
                    } else {
                        total += std::fs::copy(&sp, &dp)?;
                    }
                }
                Ok(total)
            }
            if path.is_dir() {
                let bytes = copy_dir_recursive(&path, &dest)
                    .map_err(|e| format!("copy dir failed: {}", e))?;
                Ok(format!("OK copy dir verified: {} -> {} ({} bytes)", path.display(), dest.display(), bytes))
            } else {
                if let Some(parent) = dest.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent).ok();
                    }
                }
                let bytes = std::fs::copy(&path, &dest)
                    .map_err(|e| format!("copy file failed: {}", e))?;
                Ok(format!("OK copy verified: {} -> {} ({} bytes)", path.display(), dest.display(), bytes))
            }
        }
        "info" => {
            // Headless (no overlay): metadata summary
            let meta = std::fs::metadata(&path)
                .map_err(|e| format!("info failed for '{}': {}", path.display(), e))?;
            let kind = if meta.is_dir() { "dir" } else { "file" };
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            Ok(format!("INFO kind={} size={}B modified_unix={} path={}", kind, meta.len(), modified_ms, path.display()))
        }
        "zip" => {
            let to_raw = args.get("to").and_then(|v| v.as_str()).unwrap_or("");
            if to_raw.trim().is_empty() {
                return Err("'to' zip path is required for zip".to_string());
            }
            let dest = resolve_dap_fs_path(to_raw, base_opt)?;
            #[cfg(windows)]
            {
                let src_esc = path.to_string_lossy().replace('\'', "''");
                let dst_esc = dest.to_string_lossy().replace('\'', "''");
                let ps = format!("Compress-Archive -Path '{}' -DestinationPath '{}' -Force", src_esc, dst_esc);
                let mut cmd = std::process::Command::new("powershell");
                cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps]);
                apply_hidden_window(&mut cmd);
                let out = cmd.output().map_err(|e| format!("zip failed: {}", e))?;
                if !out.status.success() {
                    return Err(format!("zip failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
                }
            }
            #[cfg(not(windows))]
            {
                let out = std::process::Command::new("zip")
                    .args(["-r", &dest.to_string_lossy(), &path.to_string_lossy()])
                    .output()
                    .map_err(|e| format!("zip failed: {}", e))?;
                if !out.status.success() {
                    return Err(format!("zip failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
                }
            }
            let sz = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            Ok(format!("OK zip verified: {} ({} bytes)", dest.display(), sz))
        }
        "unzip" => {
            let to_raw = args.get("to").and_then(|v| v.as_str()).unwrap_or("");
            if to_raw.trim().is_empty() {
                return Err("'to' destination folder is required for unzip".to_string());
            }
            let dest = resolve_dap_fs_path(to_raw, base_opt)?;
            std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            #[cfg(windows)]
            {
                let src_esc = path.to_string_lossy().replace('\'', "''");
                let dst_esc = dest.to_string_lossy().replace('\'', "''");
                let ps = format!("Expand-Archive -Path '{}' -DestinationPath '{}' -Force", src_esc, dst_esc);
                let mut cmd = std::process::Command::new("powershell");
                cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps]);
                apply_hidden_window(&mut cmd);
                let out = cmd.output().map_err(|e| format!("unzip failed: {}", e))?;
                if !out.status.success() {
                    return Err(format!("unzip failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
                }
            }
            #[cfg(not(windows))]
            {
                let out = std::process::Command::new("unzip")
                    .args(["-o", &path.to_string_lossy(), "-d", &dest.to_string_lossy()])
                    .output()
                    .map_err(|e| format!("unzip failed: {}", e))?;
                if !out.status.success() {
                    return Err(format!("unzip failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
                }
            }
            Ok(format!("OK unzip verified: {} -> {}", path.display(), dest.display()))
        }
        "trash" | "delete" => {
            move_to_os_trash(&path)?;
            if !path.exists() {
                Ok(format!("OK moved to OS Trash/Recycle Bin: {}", path.display()))
            } else {
                Err(format!("trash verification failed (still exists): {}", path.display()))
            }
        }
        _ => Err(format!("unknown dap_fs action '{}'", action)),
    }
}

fn clipboard_get_text() -> Result<String, String> {
    #[cfg(windows)]
    {
        if let Some(s) = crate::platform::read_clipboard_native() {
            return Ok(s);
        }
        let mut cmd = std::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Clipboard"]);
        apply_hidden_window(&mut cmd);
        let out = cmd.output().map_err(|e| format!("clipboard read failed: {}", e))?;
        return Ok(String::from_utf8_lossy(&out.stdout).trim_end_matches(&['\r', '\n'][..]).to_string());
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("pbpaste").output().map_err(|e| e.to_string())?;
        return Ok(String::from_utf8_lossy(&out.stdout).to_string());
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let out = std::process::Command::new("xclip").args(["-selection", "clipboard", "-o"]).output().map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
}

fn clipboard_set_text(text: &str) -> Result<(), String> {
    use std::io::Write;
    #[cfg(windows)]
    {
        let payload: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "clip"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        apply_hidden_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| format!("clipboard write failed: {}", e))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&payload);
        }
        let _ = child.wait();
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        let mut child = std::process::Command::new("pbcopy")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
        return Ok(());
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let mut child = std::process::Command::new("xclip")
            .args(["-selection", "clipboard"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
        Ok(())
    }
}

/// Clipboard helper: `get`/`set` are HEADLESS (no DAP overlay).
/// `paste` activates DAP overlay because it sends Ctrl+V to the session's window.
pub fn dap_clip_for_session(session_id: &str, args: &serde_json::Value) -> Result<String, String> {
    let key = if session_id.trim().is_empty() { "__default__" } else { session_id.trim() };
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
    match action.as_str() {
        "get" => {
            let txt = clipboard_get_text()?;
            if txt.is_empty() {
                return Ok("CLIPBOARD empty".to_string());
            }
            let max_chars = 4000usize;
            let total = txt.chars().count();
            let shown: String = txt.chars().take(max_chars).collect();
            let tail = if total > max_chars { format!("\n...[truncated {} chars]", total - max_chars) } else { String::new() };
            Ok(format!("CLIPBOARD ({} chars):\n{}{}", total, shown, tail))
        }
        "set" => {
            let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            if text.is_empty() {
                return Err("'text' is required for clipboard set".to_string());
            }
            clipboard_set_text(text)?;
            Ok(format!("OK clipboard set ({} chars)", text.chars().count()))
        }
        "paste" => {
            let text = args.get("text").and_then(|v| v.as_str());
            if let Some(t) = text {
                if !t.is_empty() {
                    clipboard_set_text(t)?;
                }
            }
            let (_color, cancel_flag) = begin_session_action(key)?;
            if cancel_flag.load(Ordering::Relaxed) {
                finish_session_action(key);
                return Err(action_cancelled_err());
            }
            let res = {
                let _g = input_dispatch_lock().lock().map_err(|_| "input lock poisoned".to_string())?;
                focus_session_window_if_multi(key);
                current_provider().perform_key_combo("ctrl+v")
            };
            finish_session_action(key);
            res?;
            Ok("OK clipboard paste (ctrl+v)".to_string())
        }
        _ => Err(format!("unknown dap_clip action '{}' (use get|set|paste)", action)),
    }
}

/// Application & window helper (activates DAP overlay + auto-snap in multi-DAP mode).
pub fn dap_app_for_session(session_id: &str, args: &serde_json::Value) -> Result<String, String> {
    let key = if session_id.trim().is_empty() { "__default__" } else { session_id.trim() };
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
    let target = args.get("target").or_else(|| args.get("app")).or_else(|| args.get("url")).and_then(|v| v.as_str()).unwrap_or("").trim();

    let (_color, cancel_flag) = begin_session_action(key)?;
    if cancel_flag.load(Ordering::Relaxed) {
        finish_session_action(key);
        return Err(action_cancelled_err());
    }

    let result = match action.as_str() {
        "launch" | "open_url" => {
            if target.is_empty() {
                finish_session_action(key);
                return Err(format!("'target' is required for dap_app {}", action));
            }
            let prev_fg = win_tile::foreground_tileable_hwnd();
            let path_handled = if action == "launch" {
                let candidate = resolve_dap_fs_path(target, None).ok();
                if let Some(ref p) = candidate {
                    if p.exists() {
                        if let Err(e) = open_path_with_os(p, p.is_dir()) {
                            finish_session_action(key);
                            return Err(e);
                        }
                        true
                    } else if target.contains('\\') || target.contains('/') {
                        finish_session_action(key);
                        return Err(format!("launch failed: path does not exist: {}", p.display()));
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };

            if !path_handled {
                #[cfg(windows)]
                {
                    let mut cmd = std::process::Command::new("cmd");
                    let browser = args.get("browser").and_then(|v| v.as_str()).unwrap_or("").trim();
                    if action == "open_url" && !browser.is_empty() {
                        cmd.args(["/C", "start", "", browser, target]);
                    } else {
                        cmd.args(["/C", "start", "", target]);
                    }
                    cmd.stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null());
                    apply_hidden_window(&mut cmd);
                    cmd.spawn().map_err(|e| format!("failed to launch '{}': {}", target, e))?;
                }
                #[cfg(target_os = "macos")]
                {
                    let mut cmd = std::process::Command::new("open");
                    if action == "open_url" {
                        let browser = args.get("browser").and_then(|v| v.as_str()).unwrap_or("").trim();
                        if !browser.is_empty() {
                            cmd.args(["-a", browser, target]);
                        } else {
                            cmd.arg(target);
                        }
                    } else {
                        cmd.args(["-a", target]);
                    }
                    cmd.spawn().map_err(|e| format!("failed to launch '{}': {}", target, e))?;
                }
                #[cfg(all(not(windows), not(target_os = "macos")))]
                {
                    let bin = if action == "open_url" { "xdg-open" } else { target };
                    let mut cmd = std::process::Command::new(bin);
                    if action == "open_url" {
                        cmd.arg(target);
                    }
                    cmd.spawn().map_err(|e| format!("failed to launch '{}': {}", target, e))?;
                }
            }

            let mut bound_now = false;
            for _ in 0..16 {
                if cancel_flag.load(Ordering::Relaxed) {
                    finish_session_action(key);
                    return Err(action_cancelled_err());
                }
                std::thread::sleep(std::time::Duration::from_millis(120));
                if let Some(fg) = win_tile::foreground_tileable_hwnd() {
                    if Some(fg) != prev_fg && !is_hwnd_occupied_by_other(key, fg) {
                        release_session_bound_hwnd(key);
                        if bind_session_window(key, fg).is_ok() {
                            bound_now = true;
                            if is_multi_dap_active() {
                                retile_active_sessions_if_multi();
                            }
                            break;
                        }
                    }
                }
            }
            let fg_title = if bound_now { current_provider().foreground_window_title() } else { String::new() };
            let mut msg = format!("OK {} '{}'", action, target);
            if !fg_title.is_empty() {
                msg.push_str(&format!(" | window={:?}", fg_title));
            }
            Ok(msg)
        }
        "focus" => {
            if let Some(hwnd) = get_session_bound_hwnd(key) {
                win_tile::focus_hwnd(hwnd);
                Ok("OK focused session window".to_string())
            } else {
                Err("No window bound to this session yet. Use dap_app launch/open_url or dap_observe.".to_string())
            }
        }
        "minimize" | "maximize" | "close" => {
            let Some(hwnd) = get_session_bound_hwnd(key) else {
                finish_session_action(key);
                return Err("No window bound to this session.".to_string());
            };
            #[cfg(windows)]
            {
                extern "system" {
                    fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
                    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
                }
                unsafe {
                    match action.as_str() {
                        "minimize" => { ShowWindow(hwnd, 6); }
                        "maximize" => { ShowWindow(hwnd, 3); }
                        "close" => { PostMessageW(hwnd, 0x0010, 0, 0); }
                        _ => {}
                    }
                }
            }
            if action == "close" {
                release_session_bound_hwnd(key);
            }
            Ok(format!("OK {} session window", action))
        }
        _ => Err(format!("unknown dap_app action '{}' (use launch|open_url|focus|minimize|maximize|close)", action)),
    };

    finish_session_action(key);
    result.map(|mut txt| {
        if let Some(zone_line) = format_zone_notice(key) {
            txt.push_str(" | ");
            txt.push_str(&zone_line);
        }
        txt
    })
}

/// System controls helper (activates DAP overlay).
pub fn dap_sys_for_session(session_id: &str, args: &serde_json::Value) -> Result<String, String> {
    let key = if session_id.trim().is_empty() { "__default__" } else { session_id.trim() };
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
    let (_color, _cancel_flag) = begin_session_action(key)?;
    let res = match action.as_str() {
        "open_settings" => {
            let page = args.get("target").or_else(|| args.get("page")).and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
            #[cfg(windows)]
            {
                let uri = match page.as_str() {
                    "sound" | "audio" => "ms-settings:sound",
                    "display" | "screen" => "ms-settings:display",
                    "wifi" => "ms-settings:network-wifi",
                    "network" => "ms-settings:network-status",
                    "bluetooth" => "ms-settings:bluetooth",
                    "apps" => "ms-settings:appsfeatures",
                    "storage" => "ms-settings:storagesense",
                    "personalization" | "theme" => "ms-settings:personalization",
                    _ => "ms-settings:",
                };
                let mut cmd = std::process::Command::new("cmd");
                cmd.args(["/C", "start", "", uri]);
                apply_hidden_window(&mut cmd);
                cmd.spawn().map_err(|e| format!("open_settings failed: {}", e))?;
                Ok(format!("OK opened OS settings: {}", uri))
            }
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open").arg("x-apple.systempreferences:").spawn().map_err(|e| e.to_string())?;
                Ok("OK opened System Settings".to_string())
            }
            #[cfg(all(not(windows), not(target_os = "macos")))]
            {
                let _ = page;
                std::process::Command::new("gnome-control-center").spawn().map_err(|e| e.to_string())?;
                Ok("OK opened Settings".to_string())
            }
        }
        "notify" => {
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("Decia");
            let body = args.get("text").or_else(|| args.get("message")).and_then(|v| v.as_str()).unwrap_or("");
            crate::platform::show_native_notification(title, body, true);
            Ok("OK notification sent".to_string())
        }
        "volume" => {
            let op = args.get("target").or_else(|| args.get("op")).and_then(|v| v.as_str()).unwrap_or("mute").trim().to_ascii_lowercase();
            #[cfg(windows)]
            {
                let vk = match op.as_str() {
                    "up" => Some(0xAFu16),
                    "down" => Some(0xAEu16),
                    "mute" | "toggle" => Some(0xADu16),
                    _ => None,
                };
                if let Some(code) = vk {
                    let ps = format!("(New-Object -ComObject WScript.Shell).SendKeys([char]{})", code);
                    let mut cmd = std::process::Command::new("powershell");
                    cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps]);
                    apply_hidden_window(&mut cmd);
                    let _ = cmd.status();
                    Ok(format!("OK volume {}", op))
                } else {
                    Err("volume target must be up|down|mute".to_string())
                }
            }
            #[cfg(not(windows))]
            {
                Err(format!("volume '{}' not implemented on this OS yet", op))
            }
        }
        _ => Err(format!("unknown dap_sys action '{}' (use open_settings|volume|notify)", action)),
    };
    finish_session_action(key);
    res
}

pub fn dap_reset() {
    if let Ok(mut map) = session_observers().lock() {
        map.clear();
    }
}

// ============================================================================
// HTTP / SSE handlers for DAP overlay & virtual cursor windows
// ============================================================================

pub async fn dap_overlay_html() -> axum::response::Html<&'static str> {
    axum::response::Html(include_str!("overlay.html"))
}

pub async fn dap_cursor_overlay_html() -> axum::response::Html<&'static str> {
    axum::response::Html(include_str!("cursor.html"))
}

pub async fn dap_status_handler() -> axum::Json<serde_json::Value> {
    axum::Json(current_dap_status_json())
}

pub async fn dap_select_handler(
    axum::Json(body): axum::Json<serde_json::Value>,
) -> axum::Json<serde_json::Value> {
    let sid = body.get("session_id").and_then(|v| v.as_str()).unwrap_or("");
    let ok = select_target_session(sid);
    axum::Json(serde_json::json!({ "ok": ok, "target_session_id": sid }))
}

pub async fn dap_events_sse() -> axum::response::Response {
    use axum::response::IntoResponse;
    let rx = subscribe_events();
    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    return Some((Ok::<axum::response::sse::Event, std::convert::Infallible>(axum::response::sse::Event::default().data(ev.to_string())), rx));
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    let mut resp = axum::response::Sse::new(stream).into_response();
    resp.headers_mut().insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
        axum::http::HeaderValue::from_static("*"),
    );
    resp
}

pub async fn pending_focus_handler() -> axum::Json<serde_json::Value> {
    let sid = crate::platform::take_pending_focus_session();
    axum::Json(serde_json::json!({ "session_id": sid }))
}

/// Cross-platform helper to suppress visible console windows for child helper processes.
#[allow(dead_code)]
pub fn apply_hidden_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

#[cfg(not(windows))]
struct UnsupportedProvider;

#[cfg(not(windows))]
impl AccessibilityProvider for UnsupportedProvider {
    fn capture_scope(&self, _scope: ObserveScope) -> Result<UiSnapshot, String> {
        Err("DAP Accessibility backend is currently implemented for Windows (macOS AX / Linux AT-SPI2 pending).".to_string())
    }
    fn foreground_window_title(&self) -> String {
        String::new()
    }
    fn perform_mouse_move(&self, _x: i32, _y: i32) -> Result<(), String> {
        Err("DAP input backend is currently implemented for Windows.".to_string())
    }
    fn perform_mouse_click(&self, _x: i32, _y: i32, _button: &str, _count: u32) -> Result<(), String> {
        Err("DAP input backend is currently implemented for Windows.".to_string())
    }
    fn perform_mouse_drag(&self, _fx: i32, _fy: i32, _tx: i32, _ty: i32) -> Result<(), String> {
        Err("DAP input backend is currently implemented for Windows.".to_string())
    }
    fn perform_mouse_scroll(&self, _x: Option<i32>, _y: Option<i32>, _dx: i32, _dy: i32) -> Result<(), String> {
        Err("DAP input backend is currently implemented for Windows.".to_string())
    }
    fn perform_type_text(&self, _text: &str) -> Result<(), String> {
        Err("DAP input backend is currently implemented for Windows.".to_string())
    }
    fn perform_key_combo(&self, _combo: &str) -> Result<(), String> {
        Err("DAP input backend is currently implemented for Windows.".to_string())
    }
}

// ============================================================================
// Windows Backend (zero-dependency Win32 FFI for mouse/keyboard + UIA bridge)
// ============================================================================

#[cfg(windows)]
mod windows_backend {
    use super::*;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    pub struct WindowsDapProvider;

    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;

    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;

    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const MOUSEEVENTF_HWHEEL: u32 = 0x1000;

    const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    const WHEEL_DELTA: i32 = 120;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union InputUnion {
        mi: MouseInput,
        ki: KeybdInput,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Input {
        r#type: u32,
        u: InputUnion,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
        fn GetForegroundWindow() -> isize;
        fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
    }

    fn get_cursor_pos() -> Option<(i32, i32)> {
        let mut pt = Point { x: 0, y: 0 };
        let ok = unsafe { GetCursorPos(&mut pt) };
        if ok != 0 { Some((pt.x, pt.y)) } else { None }
    }

    fn screen_size() -> (i32, i32) {
        unsafe {
            let w = GetSystemMetrics(SM_CXSCREEN).max(1);
            let h = GetSystemMetrics(SM_CYSCREEN).max(1);
            (w, h)
        }
    }

    fn send_inputs(inputs: &[Input]) -> Result<(), String> {
        if inputs.is_empty() {
            return Ok(());
        }
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<Input>() as i32,
            )
        };
        if sent == 0 {
            Err("SendInput failed (blocked or insufficient privilege)".to_string())
        } else {
            Ok(())
        }
    }

    fn mouse_event(flags: u32, mouse_data: u32) -> Input {
        Input {
            r#type: INPUT_MOUSE,
            u: InputUnion {
                mi: MouseInput {
                    dx: 0,
                    dy: 0,
                    mouse_data,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }
    }

    fn is_extended_vk(vk: u16) -> bool {
        matches!(
            vk,
            0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C
        )
    }

    fn vk_event(vk: u16, key_up: bool) -> Input {
        let mut flags = if key_up { KEYEVENTF_KEYUP } else { 0 };
        if is_extended_vk(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: vk,
                    w_scan: 0,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }
    }

    fn unicode_event(ch: u16, key_up: bool) -> Input {
        Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: 0,
                    w_scan: ch,
                    dw_flags: KEYEVENTF_UNICODE | if key_up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }
    }

    fn key_name_to_vk(name: &str) -> Option<u16> {
        let lower = name.trim().to_ascii_lowercase();
        let vk = match lower.as_str() {
            "ctrl" | "control" => 0x11,
            "alt" | "menu" => 0x12,
            "shift" => 0x10,
            "win" | "super" | "meta" | "lwin" => 0x5B,
            "enter" | "return" => 0x0D,
            "tab" => 0x09,
            "esc" | "escape" => 0x1B,
            "space" => 0x20,
            "backspace" | "bs" => 0x08,
            "delete" | "del" => 0x2E,
            "insert" | "ins" => 0x2D,
            "home" => 0x24,
            "end" => 0x23,
            "pgup" | "pageup" => 0x21,
            "pgdn" | "pagedown" => 0x22,
            "left" => 0x25,
            "up" => 0x26,
            "right" => 0x27,
            "down" => 0x28,
            "f1" => 0x70,
            "f2" => 0x71,
            "f3" => 0x72,
            "f4" => 0x73,
            "f5" => 0x74,
            "f6" => 0x75,
            "f7" => 0x76,
            "f8" => 0x77,
            "f9" => 0x78,
            "f10" => 0x79,
            "f11" => 0x7A,
            "f12" => 0x7B,
            s if s.len() == 1 => {
                let b = s.as_bytes()[0].to_ascii_uppercase();
                if b.is_ascii_alphanumeric() {
                    b as u16
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        Some(vk)
    }

    fn foreground_title_fallback() -> String {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd == 0 {
                return String::new();
            }
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if len > 0 {
                String::from_utf16_lossy(&buf[..len as usize])
            } else {
                String::new()
            }
        }
    }

    #[derive(Deserialize)]
    struct RawWin {
        process: String,
        title: String,
        minimized: bool,
        active: bool,
        #[serde(default)]
        hwnd: isize,
    }

    #[derive(Deserialize)]
    struct RawElem {
        role: String,
        name: String,
        value: Option<String>,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        enabled: bool,
        focused: bool,
        is_password: bool,
    }

    #[derive(Deserialize)]
    struct RawCapture {
        process: String,
        title: String,
        windows: Vec<RawWin>,
        elements: Vec<RawElem>,
    }

    fn run_uia_capture(scope: ObserveScope, target_hwnd: Option<isize>) -> Result<RawCapture, String> {
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Child, ChildStdin, ChildStdout, Stdio};

        struct UiaWorker {
            _child: Child,
            stdin: ChildStdin,
            stdout: BufReader<ChildStdout>,
        }

        fn spawn_worker() -> Result<UiaWorker, String> {
            // Persistent hidden PowerShell UIA worker:
            // - Loads UIAutomation assemblies ONCE (no repeated startup cost).
            // - Receives "<scope>|<fgHwnd>" on stdin, writes one JSON line on stdout.
            // - Uses NO `Add-Type -MemberDefinition` (zero `csc.exe` compile latency).
            // - Never assigns to `$pid` (read-only in PowerShell).
            // - Never reads password field values.
            let worker_script = r#"$ErrorActionPreference='SilentlyContinue'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
[Console]::InputEncoding = [System.Text.Encoding]::UTF8
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$AE = [System.Windows.Automation.AutomationElement]
$TS = [System.Windows.Automation.TreeScope]
$root = $AE::RootElement
$walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
$procCache = @{}
function Get-ProcNameCached($procId) {
  if ($procCache.ContainsKey($procId)) { return $procCache[$procId] }
  $pn = (Get-Process -Id $procId -ErrorAction SilentlyContinue).ProcessName
  if ($pn) { $pn = "$pn.exe" } else { $pn = "unknown" }
  $procCache[$procId] = $pn
  return $pn
}
while ($true) {
  $line = [Console]::In.ReadLine()
  if ($null -eq $line) { break }
  $parts = $line.Split('|')
  $scope = $parts[0]
  $fgHwnd = [IntPtr]::Zero
  if ($parts.Length -ge 2) {
    $parsed = 0L
    if ([long]::TryParse($parts[1], [ref]$parsed) -and $parsed -ne 0) {
      $fgHwnd = [IntPtr]$parsed
    }
  }
  $wins = New-Object System.Collections.Generic.List[object]
  $fgTitle = ''
  $fgProc = ''
  $fgEl = $null
  $allWins = $root.FindAll($TS::Children, [System.Windows.Automation.Condition]::TrueCondition)
  foreach ($w in $allWins) {
    try {
      $t = $w.Current.Name
      if ([string]::IsNullOrWhiteSpace($t)) { continue }
      if ($t -like 'Decia DAP*' -or $t -eq 'Decia Voice') { continue }
      $cls = $w.Current.ClassName
      if ($cls -eq 'Shell_TrayWnd' -or $cls -eq 'Progman' -or $cls -eq 'WorkerW') { continue }
      $pn = Get-ProcNameCached $w.Current.ProcessId
      if ($pn -eq 'Decia.exe' -and $scope -ne 'active') { continue }
      $hw = [IntPtr]$w.Current.NativeWindowHandle
      $isAct = ($fgHwnd -ne [IntPtr]::Zero -and $hw -eq $fgHwnd)
      $isMin = $false
      try {
        $wp = $w.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern)
        if ($wp.Current.WindowVisualState -eq [System.Windows.Automation.WindowVisualState]::Minimized) { $isMin = $true }
      } catch {}
      $wins.Add(@{ process=$pn; title=$t; minimized=$isMin; active=$isAct; hwnd=[long]$hw })
      if ($isAct) { $fgEl = $w; $fgTitle = $t; $fgProc = $pn }
    } catch {}
  }
  if (-not $fgEl -and $fgHwnd -ne [IntPtr]::Zero) {
    try {
      $cand = $AE::FromHandle($fgHwnd)
      if ($cand) {
        $fgEl = $cand
        $fgTitle = $cand.Current.Name
        $fgProc = Get-ProcNameCached $cand.Current.ProcessId
      }
    } catch {}
  }
  $max = 120
  $elems = New-Object System.Collections.Generic.List[object]
  function AddEl($el, $limit, $allowEmptyNonInteractive) {
    if ($null -eq $el -or $elems.Count -ge $limit) { return $false }
    try {
      $cur = $el.Current
      if ($cur.IsOffscreen) { return $false }
      $ct = $cur.ControlType.ProgrammaticName -replace '^ControlType\.',''
      $name = $cur.Name
      $isPw = $cur.IsPassword
      $rect = $cur.BoundingRectangle
      $val = $null
      if (-not $isPw -and ($ct -eq 'Edit' -or $ct -eq 'Document' -or $ct -eq 'ComboBox')) {
        try {
          $vp = $el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
          if ($vp) { $val = $vp.Current.Value }
        } catch {}
      }
      $hasRect = (-not [double]::IsInfinity($rect.X) -and $rect.Width -gt 0 -and $rect.Height -gt 0)
      $interactive = ($ct -match '^(Button|SplitButton|Hyperlink|Edit|Document|CheckBox|RadioButton|ComboBox|ListItem|TreeItem|MenuItem|TabItem)$')
      if ($hasRect -and ($interactive -or ($allowEmptyNonInteractive -and (-not [string]::IsNullOrWhiteSpace($name) -or -not [string]::IsNullOrWhiteSpace($val))))) {
        $elems.Add(@{
          role=$ct; name=if($name){$name}else{''}; value=$val;
          x=[int]$rect.X; y=[int]$rect.Y; w=[int]$rect.Width; h=[int]$rect.Height;
          enabled=[bool]$cur.IsEnabled; focused=[bool]$cur.HasKeyboardFocus; is_password=[bool]$isPw
        })
      }
      return $true
    } catch { return $false }
  }
  function Walk($el, $depth, $maxDepth, $limit, $skipDoc, $docOnlyInteractive) {
    if ($null -eq $el -or $depth -gt $maxDepth -or $elems.Count -ge $limit) { return }
    try {
      $cur = $el.Current
      if ($cur.IsOffscreen) { return }
      if ($cur.Name -like 'Decia DAP*') { return }
      $ct = $cur.ControlType.ProgrammaticName -replace '^ControlType\.',''
      if ($skipDoc -and $ct -eq 'Document') { return }
      if ($skipDoc -and ($ct -eq 'MenuBar')) { return }
      # Structural privacy guard: hide browser bookmarks/favorites toolbars on initial observation
      if ($ct -eq 'ToolBar') {
        $tbName = if ($cur.Name) { $cur.Name.ToLowerInvariant() } else { '' }
        $tbAid = if ($cur.AutomationId) { $cur.AutomationId.ToLowerInvariant() } else { '' }
        if ($tbAid -eq 'personaltoolbar' -or $tbName -match '^(bookmarks|favorites)(\s+(bar|toolbar))?$') {
          $r = $cur.BoundingRectangle
          if (-not [double]::IsInfinity($r.X) -and $r.Width -gt 0 -and $r.Height -gt 0 -and $elems.Count -lt $limit) {
            $elems.Add(@{
              role='ToolBar'; name='[hidden bookmarks bar]'; value=$null;
              x=[int]$r.X; y=[int]$r.Y; w=[int]$r.Width; h=[int]$r.Height;
              enabled=$true; focused=$false; is_password=$false
            })
          }
          return
        }
      }
      if ($skipDoc -and $cur.Name -eq 'Bookmarks') { return }
      if ($docOnlyInteractive) {
        if ($ct -match '^(Hyperlink|Edit|ComboBox|Button|SplitButton|CheckBox|RadioButton|TabItem|MenuItem|Document|Text)$') {
          [void](AddEl $el $limit $true)
        }
      } else {
        [void](AddEl $el $limit $true)
      }
      if ($elems.Count -ge $limit) { return }
      $child = $walker.GetFirstChild($el)
      while ($null -ne $child -and $elems.Count -lt $limit) {
        Walk $child ($depth + 1) $maxDepth $limit $skipDoc $docOnlyInteractive
        $child = $walker.GetNextSibling($child)
      }
    } catch {}
  }
  if (($scope -eq 'active' -or $scope -eq 'all') -and $fgEl) {
    $docCond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, [System.Windows.Automation.ControlType]::Document)
    $docEl = $null
    try {
      $docs = $fgEl.FindAll($TS::Descendants, $docCond)
      foreach ($d in $docs) {
        try {
          if (-not $d.Current.IsOffscreen -and $d.Current.BoundingRectangle.Width -gt 200 -and $d.Current.BoundingRectangle.Height -gt 120) {
            $docEl = $d
            break
          }
        } catch {}
      }
    } catch {}
    if ($docEl) {
      # Compact browser chrome first (tabs, navigation, address bar), skipping Bookmarks/MenuBar & Document recursion
      Walk $fgEl 0 6 55 $true $false
      # Deep web-page content walk prioritizing clickable links, inputs, buttons & readable text
      Walk $docEl 0 18 $max $false $true
    } else {
      Walk $fgEl 0 10 $max $false $false
    }
  }
  if ($scope -eq 'desktop' -or $scope -eq 'all') {
    $lv = $null
    $dContainers = $root.FindAll($TS::Children, (New-Object System.Windows.Automation.OrCondition(
      (New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, 'Progman')),
      (New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, 'WorkerW'))
    )))
    foreach ($dc in $dContainers) {
      $def = $dc.FindFirst($TS::Children, (New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, 'SHELLDLL_DefView')))
      if ($def) {
        $lv = $def.FindFirst($TS::Children, (New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, 'SysListView32')))
        if ($lv) { break }
      }
    }
    if ($lv) {
      $items = $lv.FindAll($TS::Children, (New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, [System.Windows.Automation.ControlType]::ListItem)))
      foreach ($it in $items) {
        if ($elems.Count -ge $max) { break }
        [void](AddEl $it)
      }
    }
  }
  if ($scope -eq 'taskbar' -or $scope -eq 'all') {
    $tb = $root.FindFirst($TS::Children, (New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, 'Shell_TrayWnd')))
    if ($tb) { Walk $tb 0 6 $max $false $false }
  }
  $outObj = @{
    process = $fgProc
    title = $fgTitle
    windows = @($wins.ToArray())
    elements = @($elems.ToArray())
  }
  [Console]::Out.WriteLine(($outObj | ConvertTo-Json -Depth 4 -Compress))
  [Console]::Out.Flush()
}"#;

            let mut cmd = Command::new("powershell");
            cmd.args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                worker_script,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
            apply_hidden_window(&mut cmd);

            let mut child = cmd
                .spawn()
                .map_err(|e| format!("failed to spawn UIA worker: {}", e))?;
            let stdin = child
                .stdin
                .take()
                .ok_or_else(|| "failed to open UIA worker stdin".to_string())?;
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| "failed to open UIA worker stdout".to_string())?;

            Ok(UiaWorker {
                _child: child,
                stdin,
                stdout: BufReader::new(stdout),
            })
        }

        fn worker_slot() -> &'static Mutex<Option<UiaWorker>> {
            static WORKER: OnceLock<Mutex<Option<UiaWorker>>> = OnceLock::new();
            WORKER.get_or_init(|| Mutex::new(None))
        }

        let fg_hwnd = target_hwnd.unwrap_or_else(|| unsafe { GetForegroundWindow() });
        let req_line = format!("{}|{}\n", scope.as_str(), fg_hwnd);

        let mut guard = worker_slot()
            .lock()
            .map_err(|_| "UIA worker lock poisoned".to_string())?;

        // Try existing worker; if it fails (exited), respawn once.
        let mut resp_line = String::new();
        for attempt in 0..2 {
            if guard.is_none() {
                *guard = Some(spawn_worker()?);
            }
            if let Some(w) = guard.as_mut() {
                resp_line.clear();
                let write_ok = w.stdin.write_all(req_line.as_bytes()).is_ok() && w.stdin.flush().is_ok();
                if write_ok && w.stdout.read_line(&mut resp_line).is_ok() && !resp_line.trim().is_empty() {
                    break;
                }
            }
            *guard = None;
            if attempt == 1 {
                return Ok(RawCapture {
                    process: "unknown".to_string(),
                    title: foreground_title_fallback(),
                    windows: Vec::new(),
                    elements: Vec::new(),
                });
            }
        }

        serde_json::from_str::<RawCapture>(resp_line.trim())
            .map_err(|e| format!("failed to parse UIA JSON: {}", e))
    }

    impl AccessibilityProvider for WindowsDapProvider {
        fn foreground_window_title(&self) -> String {
            foreground_title_fallback()
        }

        fn capture_scope(&self, scope: ObserveScope) -> Result<UiSnapshot, String> {
            self.capture_scope_target(scope, None)
        }

        fn capture_scope_target(&self, scope: ObserveScope, target_hwnd: Option<isize>) -> Result<UiSnapshot, String> {
            let (screen_w, screen_h) = screen_size();
            let raw = run_uia_capture(scope, target_hwnd)?;
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);

            let mut children = Vec::with_capacity(raw.elements.len());
            for (idx, e) in raw.elements.into_iter().enumerate() {
                let role = if e.is_password {
                    UiRole::PasswordInput
                } else {
                    UiRole::from_uia_type(&e.role)
                };
                let interactive = role.is_interactive_role();
                children.push(UiNode {
                    id: format!("e{}", idx + 1),
                    role,
                    name: if e.is_password { "[REDACTED]".to_string() } else { e.name },
                    value: if e.is_password { None } else { e.value },
                    bounds: Some(Rect { x: e.x, y: e.y, w: e.w, h: e.h }),
                    state: UiState {
                        visible: true,
                        enabled: e.enabled,
                        focused: e.focused,
                        checked: None,
                        selected: false,
                        is_password: e.is_password,
                        interactive,
                    },
                    children: Vec::new(),
                });
            }

            let windows = raw
                .windows
                .into_iter()
                .map(|w| WindowInfo {
                    process_name: w.process,
                    title: w.title,
                    minimized: w.minimized,
                    active: w.active,
                    hwnd: w.hwnd,
                })
                .collect();

            Ok(UiSnapshot {
                timestamp_ms: ts,
                scope: scope.as_str().to_string(),
                screen_w,
                screen_h,
                process_name: if raw.process.is_empty() { "unknown".to_string() } else { raw.process },
                window_title: raw.title,
                windows,
                root: UiNode {
                    id: "root".to_string(),
                    role: UiRole::Window,
                    name: scope.as_str().to_string(),
                    value: None,
                    bounds: Some(Rect { x: 0, y: 0, w: screen_w, h: screen_h }),
                    state: UiState {
                        visible: true,
                        enabled: true,
                        ..Default::default()
                    },
                    children,
                },
            })
        }

        fn perform_mouse_move(&self, x: i32, y: i32) -> Result<(), String> {
            let ok = unsafe { SetCursorPos(x, y) };
            if ok == 0 {
                Err(format!("SetCursorPos({}, {}) failed", x, y))
            } else {
                Ok(())
            }
        }

        fn perform_mouse_click(&self, x: i32, y: i32, button: &str, count: u32) -> Result<(), String> {
            let orig = get_cursor_pos();
            self.perform_mouse_move(x, y)?;
            std::thread::sleep(std::time::Duration::from_millis(20));
            let (down, up) = match button.trim().to_ascii_lowercase().as_str() {
                "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
                "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
                _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            };
            let clicks = count.clamp(1, 3);
            let mut res = Ok(());
            for i in 0..clicks {
                if let Err(e) = send_inputs(&[mouse_event(down, 0), mouse_event(up, 0)]) {
                    res = Err(e);
                    break;
                }
                if i + 1 < clicks {
                    std::thread::sleep(std::time::Duration::from_millis(55));
                }
            }
            if let Some((ox, oy)) = orig {
                unsafe { SetCursorPos(ox, oy); }
            }
            res
        }

        fn perform_mouse_drag(&self, from_x: i32, from_y: i32, to_x: i32, to_y: i32) -> Result<(), String> {
            let orig = get_cursor_pos();
            self.perform_mouse_move(from_x, from_y)?;
            std::thread::sleep(std::time::Duration::from_millis(25));
            send_inputs(&[mouse_event(MOUSEEVENTF_LEFTDOWN, 0)])?;
            let steps = 8;
            for s in 1..=steps {
                let nx = from_x + ((to_x - from_x) * s) / steps;
                let ny = from_y + ((to_y - from_y) * s) / steps;
                let _ = self.perform_mouse_move(nx, ny);
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
            let res = send_inputs(&[mouse_event(MOUSEEVENTF_LEFTUP, 0)]);
            if let Some((ox, oy)) = orig {
                unsafe { SetCursorPos(ox, oy); }
            }
            res
        }

        fn perform_mouse_scroll(&self, x: Option<i32>, y: Option<i32>, dx: i32, dy: i32) -> Result<(), String> {
            let orig = if x.is_some() && y.is_some() { get_cursor_pos() } else { None };
            if let (Some(cx), Some(cy)) = (x, y) {
                self.perform_mouse_move(cx, cy)?;
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            let mut inputs = Vec::new();
            if dy != 0 {
                inputs.push(mouse_event(MOUSEEVENTF_WHEEL, (dy * WHEEL_DELTA) as u32));
            }
            if dx != 0 {
                inputs.push(mouse_event(MOUSEEVENTF_HWHEEL, (dx * WHEEL_DELTA) as u32));
            }
            let res = send_inputs(&inputs);
            if let Some((ox, oy)) = orig {
                unsafe { SetCursorPos(ox, oy); }
            }
            res
        }

        fn perform_type_text(&self, text: &str) -> Result<(), String> {
            let mut inputs = Vec::with_capacity(text.len() * 2);
            for unit in text.encode_utf16() {
                inputs.push(unicode_event(unit, false));
                inputs.push(unicode_event(unit, true));
            }
            for chunk in inputs.chunks(64) {
                send_inputs(chunk)?;
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            Ok(())
        }

        fn perform_key_combo(&self, combo: &str) -> Result<(), String> {
            let parts: Vec<&str> = combo
                .split('+')
                .map(|p| p.trim())
                .filter(|p| !p.is_empty())
                .collect();
            if parts.is_empty() {
                return Err("empty key combo".to_string());
            }
            let mut vks = Vec::with_capacity(parts.len());
            for p in parts {
                match key_name_to_vk(p) {
                    Some(vk) => vks.push(vk),
                    None => return Err(format!("unsupported key '{}'", p)),
                }
            }
            let mut inputs = Vec::with_capacity(vks.len() * 2);
            for &vk in &vks {
                inputs.push(vk_event(vk, false));
            }
            for &vk in vks.iter().rev() {
                inputs.push(vk_event(vk, true));
            }
            send_inputs(&inputs)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot(title: &str, button_name: &str, include_secret: bool) -> UiSnapshot {
        let mut children = vec![
            UiNode {
                id: "e1".into(),
                role: UiRole::Button,
                name: button_name.into(),
                value: None,
                bounds: Some(Rect { x: 10, y: 20, w: 80, h: 30 }),
                state: UiState {
                    visible: true,
                    enabled: true,
                    interactive: true,
                    ..Default::default()
                },
                children: vec![],
            },
            UiNode {
                id: "hidden".into(),
                role: UiRole::Text,
                name: "Should not appear".into(),
                value: None,
                bounds: None,
                state: UiState {
                    visible: false,
                    enabled: true,
                    ..Default::default()
                },
                children: vec![],
            },
        ];

        if include_secret {
            children.push(UiNode {
                id: "pw".into(),
                role: UiRole::Input,
                name: "Password".into(),
                value: Some("super-secret".into()),
                bounds: None,
                state: UiState {
                    visible: true,
                    enabled: true,
                    is_password: true,
                    interactive: true,
                    ..Default::default()
                },
                children: vec![],
            });
        }

        UiSnapshot {
            timestamp_ms: 1,
            scope: "active".into(),
            screen_w: 1920,
            screen_h: 1080,
            process_name: "firefox.exe".into(),
            window_title: title.into(),
            windows: vec![WindowInfo {
                process_name: "firefox.exe".into(),
                title: title.into(),
                minimized: false,
                active: true,
                hwnd: 0,
            }],
            root: UiNode {
                id: "root".into(),
                role: UiRole::Window,
                name: title.into(),
                value: None,
                bounds: Some(Rect { x: 0, y: 0, w: 1920, h: 1080 }),
                state: UiState {
                    visible: true,
                    enabled: true,
                    ..Default::default()
                },
                children,
            },
        }
    }

    #[test]
    fn privacy_redacts_password_and_prunes_invisible() {
        let observer = UiObserver::default();
        let snap = sample_snapshot("Browser", "New Tab", true);
        let clean = observer.sanitize_snapshot(&snap).expect("should allow window");

        assert_eq!(clean.root.children.len(), 2);
        let pw = clean.root.children.iter().find(|n| n.id == "pw").unwrap();
        assert_eq!(pw.role, UiRole::PasswordInput);
        assert_eq!(pw.name, "[REDACTED]");
        assert!(pw.value.is_none());
    }

    #[test]
    fn privacy_blocks_blacklisted_process() {
        let mut policy = PrivacyPolicy::default();
        policy.blocked_processes.insert("firefox.exe".into());
        let observer = UiObserver::new(policy, PruningConfig::default());
        let snap = sample_snapshot("Browser", "New Tab", false);
        assert!(observer.sanitize_snapshot(&snap).is_none());
    }

    #[test]
    fn observer_emits_snapshot_then_diff_and_resolves_coords() {
        let mut observer = UiObserver::default();
        let s1 = sample_snapshot("Browser", "New Tab", false);
        let out1 = observer.observe_snapshot(&s1, false).unwrap();
        assert!(out1.starts_with("WIN scope=active proc=firefox.exe"));
        assert!(out1.contains("e1 btn \"New Tab\" @50,35"));

        let target = MouseTarget { id: Some("e1".into()), x: None, y: None };
        assert_eq!(observer.resolve_target(&target).unwrap(), (50, 35));

        let s2 = sample_snapshot("Browser", "Google", false);
        let out2 = observer.observe_snapshot(&s2, false).unwrap();
        assert!(out2.starts_with("DIFF proc=firefox.exe"));
        assert!(out2.contains("~ e1 btn \"Google\" @50,35"));
    }

    #[test]
    fn observer_handles_force_full_and_window_change() {
        let mut observer = UiObserver::default();
        let s1 = sample_snapshot("Window A", "Open", false);
        let _ = observer.observe_snapshot(&s1, false).unwrap();

        let same_full = observer.observe_snapshot(&s1, true).unwrap();
        assert!(same_full.starts_with("WIN scope=active"));

        let s2 = sample_snapshot("Window B", "Open", false);
        let switched = observer.observe_snapshot(&s2, false).unwrap();
        assert!(switched.starts_with("WIN scope=active proc=firefox.exe title=\"Window B\""));
    }
}
