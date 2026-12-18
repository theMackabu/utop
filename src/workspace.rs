use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    AnyWindowHandle, AppContext, Bounds, ClipboardItem, Context, FocusHandle, KeyDownEvent,
    MouseMoveEvent, Pixels, Point, ScrollStrategy, SharedString, Size, TitlebarOptions,
    UniformListScrollHandle, Window, WindowBounds, WindowOptions, point, px, size,
};

use crate::sampler::{ProcRow, Sampler, Snapshot};
use crate::settings::{self, Settings};
use crate::theme::HISTORY;
use crate::tools::{self, Tool};

pub const INTERVALS_MS: [u64; 4] = [500, 1000, 2000, 5000];
pub const TITLEBAR_HEIGHT: f32 = 34.;

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Tab {
    Cpu,
    Memory,
    Disk,
    Gpu,
    Network,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Cpu, Tab::Memory, Tab::Disk, Tab::Gpu, Tab::Network];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Cpu => "CPU",
            Tab::Memory => "Memory",
            Tab::Disk => "Disk",
            Tab::Gpu => "GPU",
            Tab::Network => "Network",
        }
    }

    pub fn columns(self) -> &'static [Column] {
        use Column::*;
        match self {
            Tab::Cpu => &[Name, Cpu, CpuTime, Threads, Memory, Pid, User],
            Tab::Memory => &[Name, Memory, Threads, Cpu, Pid, User],
            Tab::Disk => &[Name, DiskRead, DiskWrite, Cpu, Pid, User],
            Tab::Gpu => &[Name, Gpu, Cpu, Memory, Pid, User],
            Tab::Network => &[Name, NetDown, NetUp, Cpu, Pid, User],
        }
    }

    fn default_sort(self) -> Column {
        match self {
            Tab::Cpu => Column::Cpu,
            Tab::Memory => Column::Memory,
            Tab::Disk => Column::DiskWrite,
            Tab::Gpu => Column::Gpu,
            Tab::Network => Column::NetDown,
        }
    }
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Column {
    Name,
    Cpu,
    Gpu,
    CpuTime,
    Threads,
    Memory,
    DiskRead,
    DiskWrite,
    NetDown,
    NetUp,
    Pid,
    User,
}

impl Column {
    pub fn title(self) -> &'static str {
        match self {
            Column::Name => "Process",
            Column::Cpu => "% CPU",
            Column::CpuTime => "CPU Time",
            Column::Threads => "Threads",
            Column::Memory => "Memory",
            Column::DiskRead => "Read",
            Column::DiskWrite => "Written",
            Column::NetDown => "Received",
            Column::NetUp => "Sent",
            Column::Gpu => "% GPU",
            Column::Pid => "PID",
            Column::User => "User",
        }
    }

    pub fn width(self) -> Option<f32> {
        match self {
            Column::Name => None,
            Column::Cpu | Column::Gpu => Some(124.),
            Column::CpuTime => Some(92.),
            Column::Threads => Some(72.),
            Column::Memory => Some(92.),
            Column::DiskRead | Column::DiskWrite | Column::NetDown | Column::NetUp => Some(104.),
            Column::Pid => Some(68.),
            Column::User => Some(120.),
        }
    }

    pub fn numeric(self) -> bool {
        !matches!(self, Column::Name | Column::User)
    }

    fn default_descending(self) -> bool {
        !matches!(self, Column::Name | Column::User | Column::Pid)
    }
}

#[derive(Clone, PartialEq)]
pub enum Scope {
    All,
    Mine,
    Apps,
    System,
    Name(SharedString),
}

impl Scope {
    pub fn matches(&self, row: &ProcRow) -> bool {
        match self {
            Scope::All => true,
            Scope::Mine => row.mine,
            Scope::Apps => row.app,
            Scope::System => row.system,
            Scope::Name(name) => row.name == *name,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Left,
    Right,
    Bottom,
    Graphs,
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Graph {
    Cpu,
    Gpu,
    Memory,
    Disk,
    Network,
}

impl Graph {
    pub const ALL: [Graph; 5] = [
        Graph::Cpu,
        Graph::Gpu,
        Graph::Memory,
        Graph::Disk,
        Graph::Network,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Graph::Cpu => "CPU",
            Graph::Gpu => "GPU",
            Graph::Memory => "Memory",
            Graph::Disk => "Disk",
            Graph::Network => "Network",
        }
    }
}

pub struct Dock {
    pub open: bool,
    pub size: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Totals {
    pub cpu: f32,
    pub mem: u64,
    pub disk_read: f32,
    pub disk_write: f32,
    pub net_down: f32,
    pub net_up: f32,
    pub gpu: f32,
}

impl Totals {
    fn of(row: &ProcRow) -> Self {
        Self {
            cpu: row.cpu,
            mem: row.mem,
            disk_read: row.disk_read,
            disk_write: row.disk_write,
            net_down: row.net_down,
            net_up: row.net_up,
            gpu: row.gpu,
        }
    }

    fn add(&mut self, other: &Totals) {
        self.cpu += other.cpu;
        self.mem += other.mem;
        self.disk_read += other.disk_read;
        self.disk_write += other.disk_write;
        self.net_down += other.net_down;
        self.net_up += other.net_up;
        self.gpu += other.gpu;
    }
}

pub struct ViewRow {
    pub ix: usize,
    pub depth: u16,
    pub parent: bool,
    pub expanded: bool,
    pub shown: Totals,
}

#[derive(Default)]
pub struct Counts {
    pub all: usize,
    pub mine: usize,
    pub apps: usize,
    pub system: usize,
}

#[derive(Default)]
pub struct SelectedHistory {
    pub cpu: VecDeque<f32>,
    pub mem: VecDeque<f32>,
    pub peak_cpu: f32,
    pub peak_mem: u64,
    pub disk: VecDeque<f32>,
    pub net: VecDeque<f32>,
}

pub struct ToolState {
    pub tool: Tool,
    pub target: Option<(u32, SharedString)>,
    pub lines: Vec<SharedString>,
    pub widest: usize,
    pub running: bool,
    generation: u64,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Command {
    Quit,
    ForceQuit,
    Sample,
    TogglePin,
    ToggleLeft,
    ToggleRight,
    ToggleBottom,
    ToggleGraphs,
    ToggleTree,
    TogglePause,
    TabCpu,
    TabMemory,
    TabDisk,
    TabGpu,
    TabNetwork,
    CycleInterval,
    ExpandAll,
    CollapseAll,
    Palette,
    OpenSettings,
    Shortcuts,
    About,
}

#[derive(Clone)]
pub enum MenuAction {
    Run(Command),
    Inspect,
    Popup(u32),
    Expand(u32),
    Branch(u32, bool),
    Pin(SharedString),
    Unpin(SharedString),
    Scope(Scope),
    Copy(String),
    Reveal(String),
    Zen(Graph),
    HideGraph(Graph),
    Sort(Column, bool),
}

pub struct MenuEntry {
    pub label: SharedString,
    pub action: Option<MenuAction>,
    pub danger: bool,
}

impl MenuEntry {
    fn new(label: impl Into<SharedString>, action: MenuAction) -> Self {
        Self {
            label: label.into(),
            action: Some(action),
            danger: false,
        }
    }

    fn separator() -> Self {
        Self {
            label: SharedString::default(),
            action: None,
            danger: false,
        }
    }
}

pub struct ContextMenu {
    pub position: Point<Pixels>,
    pub entries: Vec<MenuEntry>,
}

pub const MENU_WIDTH: f32 = 220.;
pub const MENU_ROW: f32 = 26.;
pub const MENU_SEPARATOR: f32 = 9.;

#[derive(Clone, Copy, PartialEq)]
pub enum Dialog {
    Settings,
    Shortcuts,
    About,
}

impl Command {
    pub const ALL: [Command; 21] = [
        Command::ExpandAll,
        Command::CollapseAll,
        Command::Quit,
        Command::ForceQuit,
        Command::Sample,
        Command::TogglePin,
        Command::ToggleTree,
        Command::ToggleLeft,
        Command::ToggleRight,
        Command::ToggleBottom,
        Command::ToggleGraphs,
        Command::TogglePause,
        Command::TabCpu,
        Command::TabMemory,
        Command::TabDisk,
        Command::TabGpu,
        Command::TabNetwork,
        Command::CycleInterval,
        Command::OpenSettings,
        Command::Shortcuts,
        Command::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Command::Quit => "Quit selected process",
            Command::ForceQuit => "Force quit selected process",
            Command::Sample => "Sample selected process",
            Command::TogglePin => "Pin or unpin selected process",
            Command::ToggleLeft => "Toggle left dock",
            Command::ToggleRight => "Toggle inspector",
            Command::ToggleBottom => "Toggle bottom dock",
            Command::ToggleGraphs => "Toggle graphs",
            Command::ToggleTree => "Toggle tree view",
            Command::TogglePause => "Pause or resume sampling",
            Command::TabCpu => "Show CPU columns",
            Command::TabMemory => "Show memory columns",
            Command::TabDisk => "Show disk columns",
            Command::TabGpu => "Show GPU columns",
            Command::TabNetwork => "Show network columns",
            Command::CycleInterval => "Change sampling interval",
            Command::Palette => "Command palette",
            Command::OpenSettings => "Open settings",
            Command::Shortcuts => "Show keyboard shortcuts",
            Command::About => "About utop",
            Command::ExpandAll => "Expand all branches",
            Command::CollapseAll => "Collapse all branches",
        }
    }

    pub fn key(self) -> Option<&'static str> {
        Some(match self {
            Command::Quit => "⌘⌫",
            Command::ForceQuit => "⌥⌘⌫",
            Command::Sample => "⌘S",
            Command::TogglePin => "⌘D",
            Command::ToggleLeft => "⌘B",
            Command::ToggleRight => "⌘R",
            Command::ToggleBottom => "⌘J",
            Command::ToggleGraphs => "⌘G",
            Command::ToggleTree => "⌘T",
            Command::TabCpu => "⌘1",
            Command::TabMemory => "⌘2",
            Command::TabDisk => "⌘3",
            Command::TabGpu => "⌘4",
            Command::TabNetwork => "⌘5",
            Command::Palette => "⌘K",
            Command::OpenSettings => "⌘,",
            Command::Shortcuts => "⌘/",
            Command::ExpandAll => "⌥⌘→",
            Command::CollapseAll => "⌥⌘←",
            Command::TogglePause | Command::CycleInterval | Command::About => return None,
        })
    }
}

pub enum PaletteItem {
    Process {
        pid: u32,
        name: SharedString,
        cpu: f32,
        mem: u64,
    },
    Command(Command),
}

pub struct Palette {
    pub query: String,
    pub items: Vec<PaletteItem>,
    pub selected: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum InspectorTab {
    Info,
    Children,
    Tool(Tool),
}

pub struct Popup {
    pub history: SelectedHistory,
    pub confirm: Option<libc::c_int>,
    pub tab: InspectorTab,
    pub lines: Vec<SharedString>,
    pub widest: usize,
    pub running: bool,
    pub scroll: UniformListScrollHandle,
    generation: u64,
    window: Option<AnyWindowHandle>,
}

impl SelectedHistory {
    fn record(&mut self, row: &ProcRow) {
        push(&mut self.cpu, row.cpu);
        push(&mut self.mem, row.mem as f32);
        push(&mut self.disk, row.disk_read + row.disk_write);
        push(&mut self.net, row.net_down + row.net_up);
        self.peak_cpu = self.peak_cpu.max(row.cpu);
        self.peak_mem = self.peak_mem.max(row.mem);
    }
}

pub struct Workspace {
    pub popups: HashMap<u32, Popup>,
    pub inspector_tab: InspectorTab,
    pub snapshot: Snapshot,
    pub view: Vec<ViewRow>,
    pub matching: usize,
    pub counts: Counts,
    pub tab: Tab,
    pub sort: Column,
    pub descending: bool,
    pub filter: String,
    pub scope: Scope,
    pub tree: bool,
    expanded: HashSet<u32>,
    pub selected: Option<u32>,
    pub confirm: Option<libc::c_int>,
    pub status: Option<SharedString>,
    pub paused: bool,
    pub interval_ix: usize,
    pub interval_menu: bool,
    pub cpu_history: VecDeque<f32>,
    pub mem_history: VecDeque<f32>,
    pub net_down_history: VecDeque<f32>,
    pub net_up_history: VecDeque<f32>,
    pub gpu_history: VecDeque<f32>,
    pub disk_read_history: VecDeque<f32>,
    pub disk_write_history: VecDeque<f32>,
    pub selected_history: SelectedHistory,
    pub left: Dock,
    pub right: Dock,
    pub bottom: Dock,
    pub graphs_open: bool,
    pub graphs_height: f32,
    pub zen: Vec<Graph>,
    pub zen_active: usize,
    pub zen_menu: bool,
    resizing: Option<Side>,
    pub tool: ToolState,
    pub palette: Option<Palette>,
    pub pinned: Vec<SharedString>,
    pub confirm_quit: bool,
    pub hidden_graphs: Vec<Graph>,
    pub dialog: Option<Dialog>,
    pub context_menu: Option<ContextMenu>,
    pub system: Vec<(&'static str, SharedString)>,
    window_bounds: Option<[f32; 4]>,
    saved: Settings,
    save_generation: u64,
    pub scroll: UniformListScrollHandle,
    pub tool_scroll: UniformListScrollHandle,
    pub palette_scroll: UniformListScrollHandle,
    pub focus: FocusHandle,
}

impl Workspace {
    pub fn new(
        sampler: Sampler,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_window_bounds(window, |this, window, cx| {
            this.track_window(window);
            cx.notify();
        })
        .detach();
        let sampler = Arc::new(Mutex::new(sampler));
        cx.spawn(async move |this, cx| {
            let mut delay = Duration::from_millis(250);
            loop {
                if this.update(cx, |this, _| this.paused).unwrap_or(false) {
                    cx.background_executor()
                        .timer(Duration::from_millis(200))
                        .await;
                    continue;
                }
                let sampler = sampler.clone();
                let snapshot = cx
                    .background_executor()
                    .spawn(async move { sampler.lock().unwrap().sample() })
                    .await;
                let Ok(next) = this.update(cx, |this, cx| {
                    if !this.paused {
                        this.prune_popups(cx);
                        this.apply(snapshot);
                        cx.notify();
                    }
                    Duration::from_millis(INTERVALS_MS[this.interval_ix])
                }) else {
                    break;
                };
                cx.background_executor().timer(delay).await;
                delay = next;
            }
        })
        .detach();

        let mut this = Self {
            snapshot: Snapshot::default(),
            view: Vec::new(),
            matching: 0,
            counts: Counts::default(),
            tab: Tab::Cpu,
            sort: Column::Cpu,
            descending: true,
            filter: String::new(),
            scope: Scope::All,
            tree: true,
            expanded: HashSet::new(),
            selected: None,
            confirm: None,
            status: None,
            paused: false,
            interval_ix: 2,
            interval_menu: false,
            cpu_history: VecDeque::with_capacity(HISTORY),
            mem_history: VecDeque::with_capacity(HISTORY),
            net_down_history: VecDeque::with_capacity(HISTORY),
            net_up_history: VecDeque::with_capacity(HISTORY),
            gpu_history: VecDeque::with_capacity(HISTORY),
            disk_read_history: VecDeque::with_capacity(HISTORY),
            disk_write_history: VecDeque::with_capacity(HISTORY),
            selected_history: SelectedHistory::default(),
            left: Dock {
                open: false,
                size: 220.,
            },
            right: Dock {
                open: false,
                size: 340.,
            },
            bottom: Dock {
                open: false,
                size: 220.,
            },
            graphs_open: true,
            graphs_height: 92.,
            zen: Vec::new(),
            zen_active: 0,
            zen_menu: false,
            resizing: None,
            tool: ToolState {
                tool: Tool::Sample,
                target: None,
                lines: Vec::new(),
                widest: 0,
                running: false,
                generation: 0,
            },
            palette: None,
            pinned: load_pins(),
            popups: HashMap::new(),
            inspector_tab: InspectorTab::Info,
            confirm_quit: true,
            hidden_graphs: Vec::new(),
            dialog: None,
            context_menu: None,
            system: crate::sampler::system_info(),
            window_bounds: settings.window,
            saved: settings.clone(),
            save_generation: 0,
            scroll: UniformListScrollHandle::new(),
            tool_scroll: UniformListScrollHandle::new(),
            palette_scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        };
        this.apply_settings(&settings);
        this.track_window(window);
        this.saved = this.current_settings();
        this
    }

    fn track_window(&mut self, window: &Window) {
        if let WindowBounds::Windowed(bounds) = window.window_bounds() {
            self.window_bounds = Some([
                bounds.origin.x / px(1.),
                bounds.origin.y / px(1.),
                bounds.size.width / px(1.),
                bounds.size.height / px(1.),
            ]);
        }
    }

    pub fn current_settings(&self) -> Settings {
        Settings {
            interval_ms: INTERVALS_MS[self.interval_ix],
            confirm_quit: self.confirm_quit,
            tree: self.tree,
            tab: self.tab,
            sort: self.sort,
            descending: self.descending,
            left_open: self.left.open,
            left_size: self.left.size,
            right_open: self.right.open,
            right_size: self.right.size,
            bottom_open: self.bottom.open,
            bottom_size: self.bottom.size,
            graphs_open: self.graphs_open,
            graphs_height: self.graphs_height,
            hidden_graphs: self.hidden_graphs.clone(),
            window: self.window_bounds,
        }
    }

    fn apply_settings(&mut self, settings: &Settings) {
        self.interval_ix = INTERVALS_MS
            .iter()
            .position(|ms| *ms == settings.interval_ms)
            .unwrap_or(2);
        self.confirm_quit = settings.confirm_quit;
        self.tree = settings.tree;
        self.tab = settings.tab;
        self.sort = settings.sort;
        self.descending = settings.descending;
        self.left.open = settings.left_open;
        self.left.size = settings.left_size.clamp(160., 420.);
        self.right.open = settings.right_open;
        self.right.size = settings.right_size.clamp(260., 560.);
        self.bottom.open = settings.bottom_open;
        self.bottom.size = settings.bottom_size.max(100.);
        self.graphs_open = settings.graphs_open;
        self.graphs_height = settings.graphs_height.max(64.);
        self.hidden_graphs = settings.hidden_graphs.clone();
        self.rebuild_view();
    }

    pub fn reset_settings(&mut self) {
        self.apply_settings(&Settings::default());
        self.status = Some("Settings reset to defaults".into());
    }

    pub fn persist(&mut self, cx: &mut Context<Self>) {
        let current = self.current_settings();
        if current == self.saved {
            return;
        }
        self.saved = current;
        self.save_generation += 1;
        let generation = self.save_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            this.update(cx, |this, _| {
                if this.save_generation == generation {
                    this.saved.save();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn flush_settings(&self) {
        self.current_settings().save();
    }

    pub fn unpin(&mut self, name: &SharedString) {
        self.pinned.retain(|p| p != name);
        save_pins(&self.pinned);
        if self.scope == Scope::Name(name.clone()) {
            self.set_scope(Scope::All);
        }
    }

    pub fn toggle_graph_hidden(&mut self, graph: Graph) {
        match self.hidden_graphs.iter().position(|g| *g == graph) {
            Some(ix) => {
                self.hidden_graphs.remove(ix);
            }
            None => self.hidden_graphs.push(graph),
        }
    }

    pub fn menu_command(&mut self, command: Command, cx: &mut Context<Self>) {
        self.status = None;
        match command {
            Command::Palette if self.palette.is_some() => {
                self.palette = None;
                return;
            }
            Command::Palette | Command::OpenSettings | Command::Shortcuts | Command::About => {
                self.palette = None;
                return self.run(command, cx);
            }
            _ => {}
        }
        if let Some(palette) = self.palette.as_mut() {
            if command == Command::Quit {
                palette.query.clear();
                self.refresh_palette();
            }
            return;
        }
        let acts_on_process = matches!(
            command,
            Command::Quit | Command::ForceQuit | Command::Sample | Command::TogglePin
        );
        if self.dialog.is_some() && acts_on_process {
            return;
        }
        self.run(command, cx);
    }

    fn open_menu(&mut self, at: Point<Pixels>, viewport: Size<Pixels>, entries: Vec<MenuEntry>) {
        let height: f32 = entries
            .iter()
            .map(|e| if e.action.is_some() { MENU_ROW } else { MENU_SEPARATOR })
            .sum::<f32>()
            + 10.;
        let x = (at.x / px(1.)).min(viewport.width / px(1.) - MENU_WIDTH - 6.);
        let y = (at.y / px(1.)).min(viewport.height / px(1.) - height - 6.);
        self.context_menu = Some(ContextMenu {
            position: Point {
                x: px(x.max(4.)),
                y: px(y.max(4.)),
            },
            entries,
        });
    }

    pub fn open_process_menu(
        &mut self,
        pid: u32,
        at: Point<Pixels>,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.select(Some(pid), cx);
        let Some(row) = self.row_by_pid(pid) else {
            return;
        };
        let name = row.name.clone();
        let mut entries = vec![
            MenuEntry::new("Inspect", MenuAction::Inspect),
            MenuEntry::new("Inspect in New Window", MenuAction::Popup(pid)),
            MenuEntry::new("Sample", MenuAction::Run(Command::Sample)),
        ];
        if let Some(view) = self.view.iter().find(|v| self.snapshot.rows[v.ix].pid == pid)
            && view.parent
            && self.filter.is_empty()
        {
            entries.push(MenuEntry::new(
                if view.expanded { "Collapse" } else { "Expand" },
                MenuAction::Expand(pid),
            ));
            entries.push(MenuEntry::new(
                "Expand All Below",
                MenuAction::Branch(pid, true),
            ));
            entries.push(MenuEntry::new(
                "Collapse All Below",
                MenuAction::Branch(pid, false),
            ));
        }
        entries.push(MenuEntry::separator());
        entries.push(if self.is_pinned(&name) {
            MenuEntry::new("Unpin from Sidebar", MenuAction::Unpin(name.clone()))
        } else {
            MenuEntry::new("Pin to Sidebar", MenuAction::Pin(name.clone()))
        });
        entries.push(MenuEntry::new(
            format!("Show Only “{name}”"),
            MenuAction::Scope(Scope::Name(name.clone())),
        ));
        entries.push(MenuEntry::separator());
        entries.push(MenuEntry::new("Copy PID", MenuAction::Copy(pid.to_string())));
        entries.push(MenuEntry::new("Copy Name", MenuAction::Copy(name.to_string())));
        if !row.exe.is_empty() {
            entries.push(MenuEntry::new("Copy Path", MenuAction::Copy(row.exe.to_string())));
            entries.push(MenuEntry::new(
                "Reveal in Finder",
                MenuAction::Reveal(row.exe.to_string()),
            ));
        }
        entries.push(MenuEntry::separator());
        entries.push(MenuEntry::new("Quit…", MenuAction::Run(Command::Quit)));
        entries.push(MenuEntry {
            danger: true,
            ..MenuEntry::new("Force Quit…", MenuAction::Run(Command::ForceQuit))
        });
        self.open_menu(at, viewport, entries);
    }

    pub fn open_graph_menu(&mut self, graph: Graph, at: Point<Pixels>, viewport: Size<Pixels>) {
        let entries = vec![
            MenuEntry::new("Open in Zen", MenuAction::Zen(graph)),
            MenuEntry::new(format!("Hide {}", graph.title()), MenuAction::HideGraph(graph)),
            MenuEntry::separator(),
            MenuEntry::new("Hide Graph Strip", MenuAction::Run(Command::ToggleGraphs)),
            MenuEntry::new("Choose Graphs…", MenuAction::Run(Command::OpenSettings)),
        ];
        self.open_menu(at, viewport, entries);
    }

    pub fn open_pin_menu(&mut self, name: SharedString, at: Point<Pixels>, viewport: Size<Pixels>) {
        let entries = vec![
            MenuEntry::new(
                format!("Show Only “{name}”"),
                MenuAction::Scope(Scope::Name(name.clone())),
            ),
            MenuEntry::new("Show All Processes", MenuAction::Scope(Scope::All)),
            MenuEntry::separator(),
            MenuEntry::new("Unpin", MenuAction::Unpin(name)),
        ];
        self.open_menu(at, viewport, entries);
    }

    pub fn open_column_menu(&mut self, column: Column, at: Point<Pixels>, viewport: Size<Pixels>) {
        let entries = vec![
            MenuEntry::new("Sort Ascending", MenuAction::Sort(column, false)),
            MenuEntry::new("Sort Descending", MenuAction::Sort(column, true)),
        ];
        self.open_menu(at, viewport, entries);
    }

    pub fn perform(&mut self, action: MenuAction, cx: &mut Context<Self>) {
        self.context_menu = None;
        match action {
            MenuAction::Run(command) => self.run(command, cx),
            MenuAction::Inspect => self.right.open = true,
            MenuAction::Popup(pid) => self.open_popup(pid, cx),
            MenuAction::Expand(pid) => self.toggle_expanded(pid),
            MenuAction::Branch(pid, open) => self.set_branch(pid, open),
            MenuAction::Pin(name) => {
                if !self.pinned.contains(&name) {
                    self.pinned.push(name);
                    save_pins(&self.pinned);
                }
            }
            MenuAction::Unpin(name) => self.unpin(&name),
            MenuAction::Scope(scope) => self.set_scope(scope),
            MenuAction::Copy(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.status = Some("Copied".into());
            }
            MenuAction::Reveal(path) => cx.reveal_path(std::path::Path::new(&path)),
            MenuAction::Zen(graph) => self.open_zen(graph),
            MenuAction::HideGraph(graph) => self.toggle_graph_hidden(graph),
            MenuAction::Sort(column, descending) => {
                self.sort = column;
                self.descending = descending;
                self.rebuild_view();
            }
        }
    }

    fn toggle_dialog(&mut self, dialog: Dialog) {
        self.interval_menu = false;
        self.dialog = if self.dialog == Some(dialog) {
            None
        } else {
            Some(dialog)
        };
    }

    fn apply(&mut self, snapshot: Snapshot) {
        push(&mut self.cpu_history, snapshot.cpu_total);
        let mem_pct = if snapshot.mem_total > 0 {
            snapshot.mem_used as f32 / snapshot.mem_total as f32 * 100.
        } else {
            0.
        };
        push(&mut self.mem_history, mem_pct);
        push(&mut self.net_down_history, snapshot.net_down);
        push(&mut self.net_up_history, snapshot.net_up);
        push(&mut self.disk_read_history, snapshot.disk_read);
        push(&mut self.disk_write_history, snapshot.disk_write);
        push(
            &mut self.gpu_history,
            snapshot.gpu.as_ref().map_or(0., |gpu| gpu.usage),
        );

        let mut counts = Counts {
            all: snapshot.rows.len(),
            ..Default::default()
        };
        for row in &snapshot.rows {
            counts.mine += row.mine as usize;
            counts.apps += row.app as usize;
            counts.system += row.system as usize;
        }
        self.counts = counts;
        self.snapshot = snapshot;

        for (pid, popup) in self.popups.iter_mut() {
            if let Some(row) = self.snapshot.rows.iter().find(|row| row.pid == *pid) {
                popup.history.record(row);
            }
        }
        match self.selected_row().cloned() {
            Some(row) => self.selected_history.record(&row),
            None => {
                self.selected = None;
                self.confirm = None;
            }
        }
        self.rebuild_view();
    }

    pub fn rebuild_view(&mut self) {
        let rows = &self.snapshot.rows;
        let needle = self.filter.to_lowercase();
        let scope = &self.scope;
        let matches = |row: &ProcRow| {
            scope.matches(row)
                && (needle.is_empty()
                    || row.name_lower.contains(&needle)
                    || pid_starts_with(row.pid, &needle))
        };
        let (sort, descending) = (self.sort, self.descending);
        self.view.clear();
        self.matching = rows.iter().filter(|row| matches(row)).count();

        if !self.tree {
            let mut order: Vec<usize> = (0..rows.len()).filter(|&i| matches(&rows[i])).collect();
            order.sort_unstable_by(|&a, &b| {
                let (ta, tb) = (Totals::of(&rows[a]), Totals::of(&rows[b]));
                compare(&rows[a], &rows[b], &ta, &tb, sort, descending)
            });
            self.view.extend(order.into_iter().map(|ix| ViewRow {
                ix,
                depth: 0,
                parent: false,
                expanded: false,
                shown: Totals::of(&rows[ix]),
            }));
            return;
        }

        let index: HashMap<u32, usize> = rows.iter().enumerate().map(|(i, r)| (r.pid, i)).collect();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); rows.len()];
        let mut roots = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            match row.ppid.filter(|&p| p > 1 && p != row.pid).and_then(|p| index.get(&p)) {
                Some(&parent) => children[parent].push(i),
                None => roots.push(i),
            }
        }

        let mut totals = vec![Totals::default(); rows.len()];
        let mut visible = vec![false; rows.len()];
        fn visit(
            i: usize,
            rows: &[ProcRow],
            children: &[Vec<usize>],
            matches: &dyn Fn(&ProcRow) -> bool,
            totals: &mut [Totals],
            visible: &mut [bool],
        ) {
            let mut total = Totals::of(&rows[i]);
            let mut any = matches(&rows[i]);
            for &child in &children[i] {
                visit(child, rows, children, matches, totals, visible);
                total.add(&totals[child]);
                any |= visible[child];
            }
            totals[i] = total;
            visible[i] = any;
        }
        for &root in &roots {
            visit(root, rows, &children, &matches, &mut totals, &mut visible);
        }

        let filtering = !needle.is_empty();
        let mut stack: Vec<(usize, u16)> = Vec::new();
        let push_sorted = |stack: &mut Vec<(usize, u16)>, nodes: &[usize], depth: u16| {
            let mut nodes: Vec<usize> = nodes.iter().copied().filter(|&i| visible[i]).collect();
            nodes.sort_unstable_by(|&a, &b| {
                compare(&rows[b], &rows[a], &totals[b], &totals[a], sort, descending)
            });
            stack.extend(nodes.into_iter().map(|i| (i, depth)));
        };
        push_sorted(&mut stack, &roots, 0);
        while let Some((ix, depth)) = stack.pop() {
            let parent = children[ix].iter().any(|&c| visible[c]);
            let expanded = parent && (filtering || self.expanded.contains(&rows[ix].pid));
            self.view.push(ViewRow {
                ix,
                depth,
                parent,
                expanded,
                shown: if parent && !expanded {
                    totals[ix]
                } else {
                    Totals::of(&rows[ix])
                },
            });
            if expanded {
                push_sorted(&mut stack, &children[ix], depth + 1);
            }
        }
    }

    pub fn open_popup(&mut self, pid: u32, cx: &mut Context<Self>) {
        if let Some(popup) = self.popups.get(&pid) {
            if let Some(window) = popup.window {
                window
                    .update(cx, |_, window, _| window.activate_window())
                    .ok();
            }
            return;
        }
        let Some(row) = self.row_by_pid(pid) else {
            return;
        };
        let title: SharedString = format!("{} ({pid})", row.name).into();
        let mut history = SelectedHistory::default();
        history.record(row);
        self.popups.insert(
            pid,
            Popup {
                history,
                confirm: None,
                tab: InspectorTab::Info,
                lines: Vec::new(),
                widest: 0,
                running: false,
                scroll: UniformListScrollHandle::new(),
                generation: 0,
                window: None,
            },
        );
        let workspace = cx.entity();
        let offset = (self.popups.len() as f32 - 1.) * 24.;
        let mut bounds = Bounds::centered(None, size(px(510.), px(640.)), cx);
        bounds.origin = bounds.origin + point(px(offset), px(offset));
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(300.), px(320.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(title.clone()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(9.), px(8.))),
                }),
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(|cx| crate::popup::InspectorPopup::new(workspace, pid, title, cx));
                window.focus(&view.read(cx).focus.clone(), cx);
                view
            },
        );
        cx.spawn(async move |this, cx| {
            let opened = opening.await;
            this.update(cx, |this, _| match opened {
                Ok(handle) => {
                    if let Some(popup) = this.popups.get_mut(&pid) {
                        popup.window = Some(handle.into());
                    }
                }
                Err(_) => {
                    this.popups.remove(&pid);
                }
            })
            .ok();
        })
        .detach();
    }

    fn prune_popups(&mut self, cx: &mut Context<Self>) {
        if self.popups.is_empty() {
            return;
        }
        let open = cx.windows();
        self.popups
            .retain(|_, popup| popup.window.is_none_or(|window| open.contains(&window)));
    }

    pub fn inspector_action(
        &mut self,
        pid: u32,
        popup: bool,
        command: Command,
        cx: &mut Context<Self>,
    ) {
        if !popup {
            return self.run(command, cx);
        }
        match command {
            Command::Quit | Command::ForceQuit => {
                let signal = if command == Command::Quit {
                    libc::SIGTERM
                } else {
                    libc::SIGKILL
                };
                if !self.confirm_quit {
                    self.send_signal(pid, signal);
                } else if let Some(popup) = self.popups.get_mut(&pid) {
                    popup.confirm = Some(signal);
                }
            }
            Command::TogglePin => {
                if let Some(name) = self.row_by_pid(pid).map(|r| r.name.clone()) {
                    match self.pinned.iter().position(|p| *p == name) {
                        Some(ix) => {
                            self.pinned.remove(ix);
                        }
                        None => self.pinned.push(name),
                    }
                    save_pins(&self.pinned);
                }
            }
            Command::Sample => {
                self.set_inspector_tab(pid, true, InspectorTab::Tool(Tool::Sample), cx)
            }
            _ => {
                self.select(Some(pid), cx);
                self.run(command, cx);
            }
        }
    }

    pub fn set_inspector_tab(
        &mut self,
        pid: u32,
        popup: bool,
        tab: InspectorTab,
        cx: &mut Context<Self>,
    ) {
        if !popup {
            self.inspector_tab = tab;
            return;
        }
        let Some(state) = self.popups.get_mut(&pid) else {
            return;
        };
        state.tab = tab;
        match tab {
            InspectorTab::Tool(Tool::Sample) => {
                state.generation += 1;
                state.running = false;
                state.lines.clear();
            }
            InspectorTab::Tool(tool) => self.run_popup_tool(pid, tool, cx),
            _ => {}
        }
    }

    pub fn run_popup_tool(&mut self, pid: u32, tool: Tool, cx: &mut Context<Self>) {
        let Some(state) = self.popups.get_mut(&pid) else {
            return;
        };
        state.generation += 1;
        state.running = true;
        state.lines.clear();
        let generation = state.generation;
        cx.spawn(async move |this, cx| {
            let lines = cx
                .background_executor()
                .spawn(async move { tools::run(tool, pid) })
                .await;
            this.update(cx, |this, cx| {
                if let Some(state) = this.popups.get_mut(&pid)
                    && state.generation == generation
                {
                    state.widest = widest(&lines);
                    state.lines = lines;
                    state.running = false;
                    state.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn inspector_confirm(&mut self, pid: u32, popup: bool, accept: bool) {
        if !popup {
            if accept {
                self.confirm_signal();
            } else {
                self.confirm = None;
            }
            return;
        }
        let signal = self.popups.get_mut(&pid).and_then(|p| p.confirm.take());
        if accept && let Some(signal) = signal {
            self.send_signal(pid, signal);
        }
    }

    pub fn selected_row(&self) -> Option<&ProcRow> {
        let pid = self.selected?;
        self.snapshot.rows.iter().find(|r| r.pid == pid)
    }

    pub fn row_by_pid(&self, pid: u32) -> Option<&ProcRow> {
        self.snapshot.rows.iter().find(|r| r.pid == pid)
    }

    pub fn is_pinned(&self, name: &SharedString) -> bool {
        self.pinned.contains(name)
    }

    pub fn select(&mut self, pid: Option<u32>, cx: &mut Context<Self>) {
        self.confirm = None;
        if self.selected == pid {
            return;
        }
        self.selected = pid;
        self.selected_history = SelectedHistory::default();
        if self.bottom.open && self.tool.tool != Tool::Sample {
            self.run_tool(cx);
        }
    }

    pub fn reveal(&mut self, pid: u32, cx: &mut Context<Self>) {
        self.filter.clear();
        self.scope = Scope::All;
        let mut cursor = pid;
        for _ in 0..64 {
            let Some(parent) = self.row_by_pid(cursor).and_then(|r| r.ppid) else {
                break;
            };
            if parent <= 1 || parent == cursor {
                break;
            }
            self.expanded.insert(parent);
            cursor = parent;
        }
        self.rebuild_view();
        self.select(Some(pid), cx);
        if let Some(ix) = self.view_position(pid) {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Center);
        }
    }

    fn view_position(&self, pid: u32) -> Option<usize> {
        self.view
            .iter()
            .position(|v| self.snapshot.rows[v.ix].pid == pid)
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.view.is_empty() {
            return;
        }
        let current = self.selected.and_then(|pid| self.view_position(pid));
        let next = match current {
            Some(ix) => (ix as isize + delta).clamp(0, self.view.len() as isize - 1) as usize,
            None => 0,
        };
        let pid = self.snapshot.rows[self.view[next].ix].pid;
        self.select(Some(pid), cx);
        self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
    }

    pub fn expand_all(&mut self) {
        self.tree = true;
        self.expanded = self
            .snapshot
            .rows
            .iter()
            .filter_map(|row| row.ppid.filter(|&parent| parent > 1 && parent != row.pid))
            .collect();
        self.rebuild_view();
    }

    pub fn collapse_all(&mut self) {
        self.expanded.clear();
        self.rebuild_view();
        if let Some(ix) = self.selected.and_then(|pid| self.view_position(pid)) {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        } else {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }

    pub fn set_branch(&mut self, pid: u32, open: bool) {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for row in &self.snapshot.rows {
            if let Some(parent) = row.ppid.filter(|&parent| parent != row.pid) {
                children.entry(parent).or_default().push(row.pid);
            }
        }
        let mut pending = vec![pid];
        while let Some(pid) = pending.pop() {
            let Some(below) = children.remove(&pid) else {
                continue;
            };
            if open {
                self.expanded.insert(pid);
            } else {
                self.expanded.remove(&pid);
            }
            pending.extend(below);
        }
        self.rebuild_view();
    }

    pub fn toggle_expanded(&mut self, pid: u32) {
        if !self.expanded.remove(&pid) {
            self.expanded.insert(pid);
        }
        self.rebuild_view();
    }

    pub fn set_sort(&mut self, column: Column) {
        if self.sort == column {
            self.descending = !self.descending;
        } else {
            self.sort = column;
            self.descending = column.default_descending();
        }
        self.rebuild_view();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.sort = tab.default_sort();
        self.descending = true;
        self.rebuild_view();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    pub fn set_scope(&mut self, scope: Scope) {
        self.scope = scope;
        self.rebuild_view();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    pub fn run(&mut self, command: Command, cx: &mut Context<Self>) {
        let needs_selection = matches!(
            command,
            Command::Quit | Command::ForceQuit | Command::Sample | Command::TogglePin
        );
        if needs_selection && self.selected.is_none() {
            self.status = Some("Select a process first".into());
            return;
        }
        match command {
            Command::Quit => self.ask(libc::SIGTERM),
            Command::ForceQuit => self.ask(libc::SIGKILL),
            Command::Sample => {
                self.bottom.open = true;
                self.tool.tool = Tool::Sample;
                self.run_tool(cx);
            }
            Command::TogglePin => {
                if let Some(name) = self.selected_row().map(|r| r.name.clone()) {
                    match self.pinned.iter().position(|p| *p == name) {
                        Some(ix) => {
                            self.pinned.remove(ix);
                        }
                        None => self.pinned.push(name),
                    }
                    save_pins(&self.pinned);
                }
            }
            Command::ToggleLeft => self.left.open = !self.left.open,
            Command::ToggleRight => self.right.open = !self.right.open,
            Command::ToggleBottom => {
                self.bottom.open = !self.bottom.open;
                if self.bottom.open && self.tool.tool != Tool::Sample {
                    self.run_tool(cx);
                }
            }
            Command::ToggleGraphs => self.graphs_open = !self.graphs_open,
            Command::ToggleTree => {
                self.tree = !self.tree;
                self.rebuild_view();
                if let Some(ix) = self.selected.and_then(|pid| self.view_position(pid)) {
                    self.scroll.scroll_to_item(ix, ScrollStrategy::Center);
                }
            }
            Command::TogglePause => self.paused = !self.paused,
            Command::TabCpu => self.set_tab(Tab::Cpu),
            Command::TabMemory => self.set_tab(Tab::Memory),
            Command::TabDisk => self.set_tab(Tab::Disk),
            Command::TabGpu => self.set_tab(Tab::Gpu),
            Command::TabNetwork => self.set_tab(Tab::Network),
            Command::Palette => {
                self.dialog = None;
                self.open_palette();
            }
            Command::OpenSettings => self.toggle_dialog(Dialog::Settings),
            Command::Shortcuts => self.toggle_dialog(Dialog::Shortcuts),
            Command::About => self.toggle_dialog(Dialog::About),
            Command::ExpandAll => self.expand_all(),
            Command::CollapseAll => self.collapse_all(),
            Command::CycleInterval => self.interval_menu = true,
        }
    }

    fn ask(&mut self, signal: libc::c_int) {
        self.confirm = Some(signal);
        if !self.confirm_quit {
            return self.confirm_signal();
        }
        self.right.open = true;
    }

    pub fn confirm_signal(&mut self) {
        let Some(signal) = self.confirm.take() else {
            return;
        };
        let Some(pid) = self.selected else {
            return;
        };
        self.send_signal(pid, signal);
    }

    fn send_signal(&mut self, pid: u32, signal: libc::c_int) {
        let Some(name) = self.row_by_pid(pid).map(|row| row.name.clone()) else {
            return;
        };
        if pid <= 1 {
            self.status = Some(format!("Refusing to signal {name} ({pid})").into());
            return;
        }
        let result = unsafe { libc::kill(pid as libc::pid_t, signal) };
        self.status = Some(if result == 0 {
            let verb = if signal == libc::SIGKILL {
                "Force quit"
            } else {
                "Asked to quit:"
            };
            format!("{verb} {name} ({pid})").into()
        } else {
            let error = std::io::Error::last_os_error();
            format!("Could not quit {name} ({pid}): {error}").into()
        });
    }

    pub fn set_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.tool.tool = tool;
        self.tool.lines.clear();
        self.tool.target = None;
        if tool != Tool::Sample {
            self.run_tool(cx);
        }
    }

    pub fn run_tool(&mut self, cx: &mut Context<Self>) {
        let Some((pid, name)) = self.selected_row().map(|r| (r.pid, r.name.clone())) else {
            self.tool.lines.clear();
            self.tool.target = None;
            return;
        };
        let tool = self.tool.tool;
        self.tool.generation += 1;
        self.tool.running = true;
        self.tool.target = Some((pid, name));
        let generation = self.tool.generation;
        cx.spawn(async move |this, cx| {
            let lines = cx
                .background_executor()
                .spawn(async move { tools::run(tool, pid) })
                .await;
            this.update(cx, |this, cx| {
                if this.tool.generation == generation {
                    this.tool.widest = widest(&lines);
                    this.tool.lines = lines;
                    this.tool.running = false;
                    this.tool_scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn open_palette(&mut self) {
        self.palette = Some(Palette {
            query: String::new(),
            items: Vec::new(),
            selected: 0,
        });
        self.refresh_palette();
    }

    fn refresh_palette(&mut self) {
        let Some(query) = self.palette.as_ref().map(|p| p.query.to_lowercase()) else {
            return;
        };
        let mut processes: Vec<(i32, &ProcRow)> = self
            .snapshot
            .rows
            .iter()
            .filter_map(|row| {
                let by_pid = pid_starts_with(row.pid, &query);
                let score = if by_pid {
                    Some(2500)
                } else {
                    fuzzy(&row.name_lower, &query)
                };
                score.map(|s| (s, row))
            })
            .collect();
        processes.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(b.1.cpu.total_cmp(&a.1.cpu)));

        let mut commands: Vec<(i32, Command)> = Command::ALL
            .into_iter()
            .filter_map(|c| fuzzy(&c.title().to_lowercase(), &query).map(|s| (s, c)))
            .collect();
        commands.sort_by(|a, b| b.0.cmp(&a.0));

        let items = processes
            .into_iter()
            .take(if query.is_empty() { 6 } else { 12 })
            .map(|(_, row)| PaletteItem::Process {
                pid: row.pid,
                name: row.name.clone(),
                cpu: row.cpu,
                mem: row.mem,
            })
            .chain(commands.into_iter().map(|(_, c)| PaletteItem::Command(c)))
            .collect();
        if let Some(palette) = self.palette.as_mut() {
            palette.items = items;
            palette.selected = 0;
        }
        self.palette_scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    pub fn accept_palette(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(palette) = self.palette.take() else {
            return;
        };
        match palette.items.get(ix) {
            Some(PaletteItem::Process { pid, .. }) => {
                self.reveal(*pid, cx);
                self.right.open = true;
            }
            Some(PaletteItem::Command(command)) => self.run(*command, cx),
            None => {}
        }
    }

    fn palette_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let Some(palette) = self.palette.as_mut() else {
            return;
        };
        let last = palette.items.len().saturating_sub(1);
        match keystroke.key.as_str() {
            "escape" => self.palette = None,
            "enter" => {
                let ix = palette.selected;
                self.accept_palette(ix, cx);
            }
            "up" | "down" => {
                palette.selected = if keystroke.key == "up" {
                    palette.selected.saturating_sub(1)
                } else {
                    (palette.selected + 1).min(last)
                };
                self.palette_scroll
                    .scroll_to_item(palette.selected, ScrollStrategy::Nearest);
            }
            _ => {
                if edit(&mut palette.query, event, cx) {
                    self.refresh_palette();
                }
            }
        }
    }

    pub fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.context_menu.take().is_some() {
            return;
        }
        if self.dialog.is_some() {
            if event.keystroke.key == "escape" {
                self.dialog = None;
            }
            return;
        }
        if self.palette.is_some() {
            self.palette_key(event, cx);
            return;
        }
        self.status = None;
        let keystroke = &event.keystroke;
        let mods = keystroke.modifiers;
        if mods.platform {
            if keystroke.key == "v" && edit(&mut self.filter, event, cx) {
                self.rebuild_view();
            }
            return;
        }
        match keystroke.key.as_str() {
            "up" => self.move_selection(-1, cx),
            "down" => self.move_selection(1, cx),
            "pageup" => self.move_selection(-20, cx),
            "pagedown" => self.move_selection(20, cx),
            "home" => self.move_selection(isize::MIN / 2, cx),
            "end" => self.move_selection(isize::MAX / 2, cx),
            "left" | "right" if self.tree => {
                let open = keystroke.key == "right";
                if let Some(pid) = self.selected
                    && let Some(ix) = self.view_position(pid)
                    && self.view[ix].parent
                    && self.view[ix].expanded != open
                {
                    self.toggle_expanded(pid);
                }
            }
            "enter" => {
                if self.confirm.is_some() {
                    self.confirm_signal();
                } else if self.selected.is_some() {
                    self.right.open = true;
                }
            }
            "escape" if self.interval_menu => self.interval_menu = false,
            "escape" if self.zen_menu => self.zen_menu = false,
            "escape" if !self.zen.is_empty() => self.close_all_zen(),
            "escape" => {
                if self.confirm.is_some() {
                    self.confirm = None;
                } else if !self.filter.is_empty() {
                    self.filter.clear();
                    self.rebuild_view();
                } else if self.scope != Scope::All {
                    self.set_scope(Scope::All);
                } else {
                    self.select(None, cx);
                }
            }
            _ => {
                if edit(&mut self.filter, event, cx) {
                    self.rebuild_view();
                    self.scroll.scroll_to_item(0, ScrollStrategy::Top);
                }
            }
        }
    }

pub fn zen_current(&self) -> Option<Graph> {
        self.zen.get(self.zen_active).copied()
    }

    pub fn open_zen(&mut self, graph: Graph) {
        self.zen_menu = false;
        self.zen_active = match self.zen.iter().position(|g| *g == graph) {
            Some(ix) => ix,
            None => {
                self.zen.push(graph);
                self.zen.len() - 1
            }
        };
    }

    pub fn close_zen(&mut self, graph: Graph) {
        self.zen_menu = false;
        if let Some(ix) = self.zen.iter().position(|g| *g == graph) {
            self.zen.remove(ix);
            if self.zen_active > ix || self.zen_active >= self.zen.len() {
                self.zen_active = self.zen_active.saturating_sub(1);
            }
        }
    }

    pub fn close_all_zen(&mut self) {
        self.zen.clear();
        self.zen_active = 0;
        self.zen_menu = false;
    }

    pub fn start_resize(&mut self, side: Side) {
        self.resizing = Some(side);
    }

    pub fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(side) = self.resizing else {
            return;
        };
        if event.pressed_button.is_none() {
            self.resizing = None;
            return;
        }
        let viewport = window.viewport_size();
        let (x, y) = (event.position.x, event.position.y);
        match side {
            Side::Left => self.left.size = (x / px(1.)).clamp(160., 420.),
            Side::Right => self.right.size = ((viewport.width - x) / px(1.)).clamp(260., 560.),
            Side::Graphs => {
                let height = y / px(1.) - TITLEBAR_HEIGHT;
                self.graphs_height = height.clamp(64., (viewport.height / px(1.)) * 0.6);
            }
            Side::Bottom => {
                let from_bottom = (viewport.height - y) / px(1.);
                self.bottom.size = from_bottom.clamp(100., (viewport.height / px(1.)) * 0.7);
            }
        }
        cx.notify();
    }

    pub fn end_resize(&mut self) {
        self.resizing = None;
    }
}

fn pid_starts_with(pid: u32, prefix: &str) -> bool {
    if prefix.is_empty() || !prefix.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let mut digits = [0u8; 10];
    let mut start = digits.len();
    let mut rest = pid;
    loop {
        start -= 1;
        digits[start] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    digits[start..].starts_with(prefix.as_bytes())
}

fn widest(lines: &[SharedString]) -> usize {
    lines
        .iter()
        .enumerate()
        .max_by_key(|(_, line)| line.len())
        .map_or(0, |(ix, _)| ix)
}

fn push(history: &mut VecDeque<f32>, value: f32) {
    if history.len() == HISTORY {
        history.pop_front();
    }
    history.push_back(value);
}

fn compare(
    a: &ProcRow,
    b: &ProcRow,
    ta: &Totals,
    tb: &Totals,
    sort: Column,
    descending: bool,
) -> Ordering {
    let ordering = match sort {
        Column::Name => a.name_lower.cmp(&b.name_lower),
        Column::Pid => a.pid.cmp(&b.pid),
        Column::Cpu => ta.cpu.total_cmp(&tb.cpu),
        Column::Memory => ta.mem.cmp(&tb.mem),
        Column::DiskRead => ta.disk_read.total_cmp(&tb.disk_read),
        Column::DiskWrite => ta.disk_write.total_cmp(&tb.disk_write),
        Column::NetDown => ta.net_down.total_cmp(&tb.net_down),
        Column::NetUp => ta.net_up.total_cmp(&tb.net_up),
        Column::Gpu => ta.gpu.total_cmp(&tb.gpu),
        Column::CpuTime => a.cpu_time_ms.cmp(&b.cpu_time_ms),
        Column::Threads => a.threads.cmp(&b.threads),
        Column::User => a.user.cmp(&b.user),
    };
    let ordering = if descending {
        ordering.reverse()
    } else {
        ordering
    };
    ordering.then(a.pid.cmp(&b.pid))
}

fn fuzzy(haystack: &str, needle: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
    }
    if haystack.starts_with(needle) {
        return Some(3000 - haystack.len() as i32);
    }
    if let Some(position) = haystack.find(needle) {
        return Some(2000 - position as i32);
    }
    let mut wanted = needle.chars().peekable();
    let (mut first, mut last) = (None, 0);
    for (i, c) in haystack.chars().enumerate() {
        if wanted.peek() == Some(&c) {
            wanted.next();
            first.get_or_insert(i);
            last = i;
        }
    }
    match (wanted.peek(), first) {
        (None, Some(first)) => Some(1000 - (last - first) as i32),
        _ => None,
    }
}

fn edit(text: &mut String, event: &KeyDownEvent, cx: &mut Context<Workspace>) -> bool {
    let keystroke = &event.keystroke;
    let mods = keystroke.modifiers;
    let before = text.len();
    match keystroke.key.as_str() {
        "backspace" if mods.platform => text.clear(),
        "backspace" if mods.alt => {
            let trimmed = text.trim_end().len();
            text.truncate(trimmed);
            let cut = text.rfind(' ').map_or(0, |i| i + 1);
            text.truncate(cut);
        }
        "backspace" => {
            text.pop();
        }
        "v" if mods.platform => {
            if let Some(pasted) = cx.read_from_clipboard().and_then(|item| item.text()) {
                text.extend(pasted.chars().filter(|c| !c.is_control()));
            }
        }
        _ => {
            if mods.platform || mods.control {
                return false;
            }
            let Some(typed) = keystroke.key_char.as_ref() else {
                return false;
            };
            if typed.chars().any(char::is_control) {
                return false;
            }
            text.push_str(typed);
        }
    }
    text.len() != before
}

fn pins_path() -> Option<PathBuf> {
    Some(settings::config_dir()?.join("pinned.txt"))
}

fn load_pins() -> Vec<SharedString> {
    pins_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| {
            text.lines()
                .filter(|line| !line.trim().is_empty())
                .map(|line| line.to_string().into())
                .collect()
        })
        .unwrap_or_default()
}

fn save_pins(pins: &[SharedString]) {
    let Some(path) = pins_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text: String = pins.iter().map(|p| format!("{p}\n")).collect();
    let _ = std::fs::write(path, text);
}
