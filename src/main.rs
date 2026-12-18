#[cfg(not(target_os = "macos"))]
compile_error!("utop only supports macOS");

mod gpu;
mod net;
mod popup;
mod render;
mod sampler;
mod settings;
mod theme;
mod tools;
mod workspace;

use gpui::{
    Action, App, Bounds, Context, KeyBinding, Menu, MenuItem, SystemMenuType, TitlebarOptions,
    Window, WindowBounds, WindowOptions, actions, point, prelude::*, px, size,
};
use gpui_platform::application;

use sampler::Sampler;
use settings::Settings;
use workspace::{Command, Workspace};

actions!(
    utop,
    [
        Quit,
        About,
        OpenSettings,
        ShowShortcuts,
        CommandPalette,
        ToggleTree,
        ToggleGraphs,
        ToggleLeftDock,
        ToggleInspector,
        ToggleBottomDock,
        TogglePause,
        ShowCpu,
        ShowMemory,
        ShowDisk,
        ShowGpu,
        ShowNetwork,
        QuitProcess,
        ForceQuitProcess,
        SampleProcess,
        PinProcess,
        Minimize,
        Zoom,
        CloseWindow,
        Hide,
        HideOthers,
        ShowAll,
        ExpandAll,
        CollapseAll,
    ]
);

fn with_workspace(
    cx: &mut App,
    f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) {
    cx.defer(move |cx| {
        let handle = cx
            .windows()
            .into_iter()
            .find_map(|window| window.downcast::<Workspace>());
        if let Some(handle) = handle {
            handle
                .update(cx, |workspace, window, cx| {
                    f(workspace, window, cx);
                    cx.notify();
                })
                .ok();
        }
    });
}

fn with_active_window(cx: &mut App, f: impl FnOnce(&mut Window) + 'static) {
    cx.defer(move |cx| {
        if let Some(window) = cx.active_window() {
            window.update(cx, |_, window, _| f(window)).ok();
        }
    });
}

fn command<A: Action>(cx: &mut App, command: Command) {
    cx.on_action(move |_: &A, cx| {
        with_workspace(
            cx,
            move |workspace: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
                workspace.menu_command(command, cx)
            },
        );
    });
}

fn register_actions(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| {
        with_workspace(cx, |workspace, _, cx| {
            workspace.flush_settings();
            cx.quit();
        });
    });
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimize, cx| with_active_window(cx, |window| window.minimize_window()));
    cx.on_action(|_: &Zoom, cx| with_active_window(cx, |window| window.zoom_window()));
    cx.on_action(|_: &CloseWindow, cx| {
        with_workspace(cx, |workspace, _, _| workspace.flush_settings());
        with_active_window(cx, |window| window.remove_window());
    });

    command::<About>(cx, Command::About);
    command::<OpenSettings>(cx, Command::OpenSettings);
    command::<ShowShortcuts>(cx, Command::Shortcuts);
    command::<CommandPalette>(cx, Command::Palette);
    command::<ToggleTree>(cx, Command::ToggleTree);
    command::<ToggleGraphs>(cx, Command::ToggleGraphs);
    command::<ToggleLeftDock>(cx, Command::ToggleLeft);
    command::<ToggleInspector>(cx, Command::ToggleRight);
    command::<ToggleBottomDock>(cx, Command::ToggleBottom);
    command::<TogglePause>(cx, Command::TogglePause);
    command::<ShowCpu>(cx, Command::TabCpu);
    command::<ShowMemory>(cx, Command::TabMemory);
    command::<ShowDisk>(cx, Command::TabDisk);
    command::<ShowGpu>(cx, Command::TabGpu);
    command::<ShowNetwork>(cx, Command::TabNetwork);
    command::<QuitProcess>(cx, Command::Quit);
    command::<ForceQuitProcess>(cx, Command::ForceQuit);
    command::<SampleProcess>(cx, Command::Sample);
    command::<PinProcess>(cx, Command::TogglePin);
    command::<ExpandAll>(cx, Command::ExpandAll);
    command::<CollapseAll>(cx, Command::CollapseAll);

    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-/", ShowShortcuts, None),
        KeyBinding::new("cmd-k", CommandPalette, None),
        KeyBinding::new("cmd-p", CommandPalette, None),
        KeyBinding::new("cmd-t", ToggleTree, None),
        KeyBinding::new("cmd-g", ToggleGraphs, None),
        KeyBinding::new("cmd-b", ToggleLeftDock, None),
        KeyBinding::new("cmd-r", ToggleInspector, None),
        KeyBinding::new("cmd-j", ToggleBottomDock, None),
        KeyBinding::new("cmd-1", ShowCpu, None),
        KeyBinding::new("cmd-2", ShowMemory, None),
        KeyBinding::new("cmd-3", ShowDisk, None),
        KeyBinding::new("cmd-4", ShowGpu, None),
        KeyBinding::new("cmd-5", ShowNetwork, None),
        KeyBinding::new("cmd-backspace", QuitProcess, None),
        KeyBinding::new("cmd-alt-backspace", ForceQuitProcess, None),
        KeyBinding::new("cmd-s", SampleProcess, None),
        KeyBinding::new("cmd-d", PinProcess, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
        KeyBinding::new("cmd-alt-right", ExpandAll, None),
        KeyBinding::new("cmd-alt-left", CollapseAll, None),
    ]);

    cx.set_menus([
        Menu::new("utop").items([
            MenuItem::action("About utop", About),
            MenuItem::separator(),
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide utop", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit utop", Quit),
        ]),
        Menu::new("View").items([
            MenuItem::action("Command Palette…", CommandPalette),
            MenuItem::separator(),
            MenuItem::action("Toggle Tree View", ToggleTree),
            MenuItem::action("Expand All", ExpandAll),
            MenuItem::action("Collapse All", CollapseAll),
            MenuItem::action("Toggle Graphs", ToggleGraphs),
            MenuItem::separator(),
            MenuItem::action("Toggle Left Dock", ToggleLeftDock),
            MenuItem::action("Toggle Bottom Dock", ToggleBottomDock),
            MenuItem::action("Toggle Inspector", ToggleInspector),
            MenuItem::separator(),
            MenuItem::action("CPU", ShowCpu),
            MenuItem::action("Memory", ShowMemory),
            MenuItem::action("Disk", ShowDisk),
            MenuItem::action("GPU", ShowGpu),
            MenuItem::action("Network", ShowNetwork),
            MenuItem::separator(),
            MenuItem::action("Pause or Resume Sampling", TogglePause),
        ]),
        Menu::new("Process").items([
            MenuItem::action("Quit Process…", QuitProcess),
            MenuItem::action("Force Quit Process…", ForceQuitProcess),
            MenuItem::separator(),
            MenuItem::action("Sample", SampleProcess),
            MenuItem::action("Pin or Unpin", PinProcess),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            MenuItem::separator(),
            MenuItem::action("Close", CloseWindow),
        ]),
        Menu::new("Help").items([MenuItem::action("Keyboard Shortcuts", ShowShortcuts)]),
    ]);
}

fn main() {
    let sampler = match Sampler::new() {
        Ok(sampler) => sampler,
        Err(error) => {
            eprintln!("utop: could not read system information: {error}");
            std::process::exit(1);
        }
    };
    let settings = Settings::load();

    application()
        .with_assets(theme::Assets)
        .run(move |cx: &mut App| {
            theme::init_fonts(&cx.text_system().all_font_names());
            register_actions(cx);

            let bounds = match settings.window {
                Some([x, y, w, h]) if w >= 760. && h >= 440. => Bounds {
                    origin: point(px(x), px(y)),
                    size: size(px(w), px(h)),
                },
                _ => Bounds::centered(None, size(px(1280.), px(800.)), cx),
            };
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(760.), px(440.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("utop".into()),
                        appears_transparent: true,
                        traffic_light_position: Some(point(px(12.), px(11.))),
                    }),
                    ..Default::default()
                },
                |window, cx| {
                    let workspace = cx.new(|cx| Workspace::new(sampler, settings, window, cx));
                    window.focus(&workspace.read(cx).focus.clone(), cx);
                    workspace
                },
            )
            .detach_and_log_err(cx);
            cx.on_window_closed(|cx, _| {
                let main_open = cx
                    .windows()
                    .into_iter()
                    .any(|window| window.downcast::<Workspace>().is_some());
                if !main_open {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
}
