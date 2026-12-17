#![cfg_attr(not(test), windows_subsystem = "windows")]

mod book;
mod chapters;
mod contrast;
mod frame;
mod native;
mod panel;
mod settings;
mod tray;

use book::Pager;
use gpui::{prelude::*, *};
use native::Hotkeys;
use panel::{Action, Section};
use settings::{Config, Scene, Settings};
use std::{ops::Range, path::PathBuf, time::Duration};
use unicode_segmentation::UnicodeSegmentation;

const INTRO: &str = "浮页　右键打开设置，选择本地 TXT 小说。\n单击左右翻页，双击隐藏，点击托盘图标恢复。按住正文拖动窗口。";

fn reading_time(text: &str, lines: &[Range<usize>], speed: u32) -> Duration {
    let mut count = 0u64;
    let mut pause = 0;
    for line in lines {
        for glyph in text[line.clone()].graphemes(true) {
            if glyph.trim().is_empty() {
                continue;
            }
            count += 1;
            pause += match glyph {
                "。" | "！" | "？" | "." | "!" | "?" | "…" => 240,
                "，" | "、" | "：" | "；" | "," | ":" | ";" => 100,
                _ => 0,
            };
        }
    }
    Duration::from_millis((count * 60_000 / u64::from(speed.clamp(100, 1200)) + pause).max(900))
}

struct Reader {
    settings: Settings,
    book: String,
    chapters: Vec<chapters::Chapter>,
    pager: Pager,
    focus: FocusHandle,
    hotkeys: Hotkeys,
    visible: bool,
    pending_save: Option<Task<()>>,
    auto_timer: Option<Task<()>>,
    color_task: Option<Task<()>>,
    sampled_color: Option<u32>,
    panel_open: bool,
}

impl Reader {
    fn current_chapter(&self) -> usize {
        self.chapters
            .partition_point(|chapter| chapter.offset <= self.pager.position())
            .saturating_sub(1)
    }

    fn open(&mut self, path: PathBuf, text: String) {
        self.auto_timer = None;
        let offset = self.settings.positions.get(&path).copied().unwrap_or(0);
        self.settings.last = Some(path);
        self.chapters = chapters::scan(&text);
        self.book = text;
        self.pager.seek(&self.book, offset);
    }

    fn label(&self) -> String {
        let Some(name) = self
            .settings
            .last
            .as_ref()
            .and_then(|path| path.file_name())
        else {
            return "未选择小说".into();
        };
        let percent = self.pager.position() * 100 / self.book.len().max(1);
        format!("{} · {percent}%", name.to_string_lossy())
    }

    fn save(&mut self, window: &Window) -> std::io::Result<()> {
        if let Some(path) = &self.settings.last {
            self.settings
                .positions
                .insert(path.clone(), self.pager.position());
        }
        self.remember_bounds(window);
        self.settings.save()
    }

    fn remember_bounds(&mut self, window: &Window) {
        if !window.is_maximized() && self.visible && window.viewport_size().height > px(0.) {
            let bounds = window.bounds();
            let viewport = window.viewport_size();
            self.settings.bounds = Some([
                bounds.origin.x.into(),
                bounds.origin.y.into(),
                viewport.width.into(),
                viewport.height.into(),
            ]);
        }
    }

    fn show(&mut self, window: &mut Window, visible: bool) {
        self.auto_timer = None;
        if !visible {
            self.color_task = None;
        }
        self.visible = visible;
        native::show(native::hwnd(window), visible);
        if visible {
            native::topmost(native::hwnd(window), self.settings.config.topmost);
            window.refresh();
        }
    }

    fn configure(
        &mut self,
        config: Config,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let old = &self.settings.config;
        let handle = native::hwnd(window);
        if config.click_through && !tray::available() {
            return Some("托盘不可用，无法开启穿透".into());
        }
        if (old.click_through != config.click_through || old.snap != config.snap)
            && !frame::configure(handle, config.click_through, config.snap)
        {
            return Some("无法更改窗口穿透或吸附状态".into());
        }
        if old.family != config.family || old.size != config.size {
            self.pager.invalidate_layout();
        }
        if old.topmost != config.topmost {
            native::topmost(handle, config.topmost);
        }
        if old.auto_color != config.auto_color
            || old.bg != config.bg
            || old.opacity != config.opacity
        {
            self.color_task = None;
            self.sampled_color = None;
        }
        self.auto_timer = None;
        self.pager.set_smart_break(config.smart_break);
        tray::sync(&config);
        self.settings.config = config;
        cx.notify();
        self.save(window)
            .err()
            .map(|_| "无法保存设置，请检查目录权限".to_string())
    }

    fn can_auto_turn(&self) -> bool {
        self.settings.config.auto_turn
            && self.settings.last.is_some()
            && self.visible
            && !self.panel_open
            && self.pager.has_next()
    }

    fn text_color(&mut self, window: &Window, cx: &mut Context<Self>) -> u32 {
        let config = &self.settings.config;
        if !config.auto_color {
            return config.fg;
        }
        if config.opacity == 100 {
            return contrast::for_background(config.bg);
        }
        if self.visible && self.color_task.is_none() {
            let handle = native::hwnd(window);
            let mut previous = self.sampled_color;
            self.color_task = Some(cx.spawn(async move |reader, cx| {
                let mut interval = Duration::from_millis(80);
                loop {
                    cx.background_executor().timer(interval).await;
                    interval = Duration::from_millis(400);
                    let color = cx
                        .background_executor()
                        .spawn(async move { contrast::sample(handle, previous) })
                        .await;
                    if color.is_some() && color != previous {
                        previous = color;
                        if reader
                            .update(cx, |reader, cx| {
                                reader.sampled_color = color;
                                cx.notify();
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            }));
        }
        self.sampled_color
            .unwrap_or_else(|| contrast::for_background(config.bg))
    }

    fn schedule_turn(&mut self, lines: &[Range<usize>], window: &Window, cx: &mut Context<Self>) {
        if self.auto_timer.is_some() || !self.can_auto_turn() {
            return;
        }
        let delay = reading_time(&self.book, lines, self.settings.config.speed);
        self.auto_timer = Some(cx.spawn_in(window, async move |reader, cx| {
            cx.background_executor().timer(delay).await;
            let _ = reader.update_in(cx, |reader, window, cx| {
                if frame::clicking() {
                    reader.auto_timer = None;
                    cx.notify();
                } else if reader.can_auto_turn() {
                    reader.turn(true, window, cx);
                }
            });
        }));
    }

    fn layout(&self, window: &Window) -> (f32, usize) {
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width) - 20.;
        let height = f32::from(viewport.height) - 6.;
        (
            width.max(1.),
            ((height / self.settings.config.line_height()) as usize).max(1),
        )
    }

    fn measure<'a>(config: &Config, window: &'a Window) -> impl FnMut(&str) -> f32 + use<'a> {
        let mut run = TextStyle {
            font_family: config.family.clone().into(),
            ..Default::default()
        }
        .to_run(0);
        let size = px(config.size as f32);
        move |text| {
            run.len = text.len();
            window
                .text_system()
                .layout_line(text, size, std::slice::from_ref(&run), None)
                .width
                .into()
        }
    }

    fn turn(&mut self, forward: bool, window: &Window, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        let (width, rows) = self.layout(window);
        let measure = Self::measure(&self.settings.config, window);
        let moved = if forward {
            self.pager.page(&self.book, width, rows, measure);
            self.pager.next()
        } else {
            self.pager.previous(&self.book, width, rows, measure)
        };
        if moved {
            self.auto_timer = None;
            let _ = self.save(window);
            cx.notify();
        }
    }
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (width, rows) = self.layout(window);
        let ranges = self.pager.page(
            &self.book,
            width,
            rows,
            Self::measure(&self.settings.config, window),
        );
        self.schedule_turn(&ranges, window, cx);
        let foreground = self.text_color(window, cx);
        let config = &self.settings.config;
        let line_height = px(config.line_height());
        let alpha = config.opacity as u32 * 255 / 100;
        div()
            .size_full()
            .overflow_hidden()
            .bg(rgba((config.bg << 8) | alpha))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|reader, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers != Modifiers::default() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "left" | "pageup" => reader.turn(false, window, cx),
                    "right" | "pagedown" | "space" => reader.turn(true, window, cx),
                    "enter" => cx.defer(|cx| open_panel(cx, None)),
                    _ => {}
                }
            }))
            .on_mouse_down(MouseButton::Right, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                cx.defer(|cx| open_panel(cx, None));
            })
            .on_scroll_wheel(cx.listener(|reader, event: &ScrollWheelEvent, window, cx| {
                let delta = event.delta.pixel_delta(px(20.)).y;
                if delta != px(0.) {
                    reader.turn(delta < px(0.), window, cx);
                }
            }))
            .child(
                div()
                    .size_full()
                    .px(px(10.))
                    .pt(px(3.))
                    .text_color(rgba(
                        (foreground << 8) | (config.text_opacity as u32 * 255 / 100),
                    ))
                    .font_family(config.family.clone())
                    .text_size(px(config.size as f32))
                    .line_height(line_height)
                    .whitespace_nowrap()
                    .children(
                        ranges
                            .into_iter()
                            .map(|range| div().h(line_height).child(self.book[range].to_owned())),
                    ),
            )
    }
}

struct Panel {
    section: Section,
    directory: Option<UniformListScrollHandle>,
    reader: WindowHandle<Reader>,
    focus: FocusHandle,
    recording: Option<usize>,
    error: Option<String>,
    notice: Option<String>,
}

impl Panel {
    fn snapshot(&self, cx: &App) -> (Config, String) {
        self.reader
            .read(cx)
            .map(|reader| (reader.settings.config.clone(), reader.label()))
            .unwrap_or_default()
    }

    fn apply(&mut self, config: Config, cx: &mut Context<Self>) {
        self.error = self
            .reader
            .update(cx, |reader, window, cx| {
                let viewport = window.viewport_size();
                let minimum_height = px(config.line_height() + 6.);
                if reader.settings.config.size != config.size && viewport.height < minimum_height {
                    window.resize(size(viewport.width, minimum_height));
                }
                reader.configure(config, window, cx)
            })
            .ok()
            .flatten();
        cx.notify();
    }

    fn set_keys(&self, keys: &[String; 4], cx: &mut App) -> Result<(), String> {
        self.reader
            .update(cx, |reader, _, _| reader.hotkeys.set(keys))
            .map_err(|err| err.to_string())?
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.recording else {
            if self.directory.is_none()
                && event.keystroke.modifiers.control
                && event.keystroke.key == "tab"
            {
                self.act(
                    Action::Navigate(self.section.next(event.keystroke.modifiers.shift)),
                    window,
                    cx,
                );
            } else if event.keystroke.key == "escape" && self.directory.take().is_some() {
                cx.notify();
            } else if event.keystroke.key == "escape" {
                window.remove_window();
            }
            return;
        };
        let (mut config, _) = self.snapshot(cx);
        let old = config.keys.clone();
        if event.keystroke.key != "escape" {
            let Some(key) = native::shortcut(&event.keystroke) else {
                self.error = Some("请使用字母、数字、方向键、翻页键或功能键".into());
                cx.notify();
                return;
            };
            if key.rsplit('+').next().is_some_and(|value| value.len() == 1)
                && !(event.keystroke.modifiers.control
                    || event.keystroke.modifiers.alt
                    || event.keystroke.modifiers.platform)
            {
                self.error = Some("字母和数字请搭配 Ctrl、Alt 或 Win 使用".into());
                cx.notify();
                return;
            }
            config.keys[index] = key;
        }
        self.recording = None;
        if let Err(error) = self.set_keys(&config.keys, cx) {
            let _ = self.set_keys(&old, cx);
            self.error = Some(error);
            cx.notify();
        } else {
            self.apply(config, cx);
        }
    }

    fn act(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let (mut config, _) = self.snapshot(cx);
        self.error = None;
        self.notice = None;
        cx.notify();
        if let Action::Record(index) = action {
            self.recording = Some(index);
            self.error = self.set_keys(&Default::default(), cx).err();
            return;
        }
        if self.recording.take().is_some() {
            self.error = self.set_keys(&config.keys, cx).err();
        }
        let hwnd = native::hwnd(window);
        match action {
            Action::Navigate(section) => {
                self.section = section;
                return;
            }
            Action::Open => return self.choose(cx),
            Action::Directory => {
                if self.directory.take().is_none() {
                    let Ok(reader) = self.reader.read(cx) else {
                        return;
                    };
                    if reader.chapters.is_empty() {
                        self.error = Some(
                            if reader.settings.last.is_some() {
                                "未识别到章节标题"
                            } else {
                                "请先选择小说"
                            }
                            .into(),
                        );
                        return;
                    }
                    let scroll = UniformListScrollHandle::new();
                    scroll.scroll_to_item(reader.current_chapter(), ScrollStrategy::Center);
                    self.directory = Some(scroll);
                }
                return;
            }
            Action::Jump(index) => {
                let _ = self.reader.update(cx, |reader, window, cx| {
                    if let Some(chapter) = reader.chapters.get(index) {
                        reader.pager.seek(&reader.book, chapter.offset);
                        reader.show(window, true);
                        let _ = reader.save(window);
                        cx.notify();
                    }
                });
                window.remove_window();
                return;
            }
            Action::Font | Action::Foreground | Action::Background => {
                cx.spawn(async move |panel, cx| {
                    let selection = cx
                        .background_executor()
                        .spawn(async move {
                            match action {
                                Action::Font => {
                                    let (family, size) =
                                        native::choose_font(hwnd, &config.family, config.size)?;
                                    config.family = family;
                                    config.size = size.clamp(10, 64);
                                }
                                Action::Foreground => {
                                    config.fg = native::choose_color(hwnd, config.fg)?;
                                    config.auto_color = false;
                                }
                                Action::Background => {
                                    config.bg = native::choose_color(hwnd, config.bg)?
                                }
                                _ => unreachable!(),
                            }
                            Some(config)
                        })
                        .await;
                    if let Some(config) = selection {
                        let _ = panel.update(cx, |panel, cx| panel.apply(config, cx));
                    }
                })
                .detach();
                return;
            }
            Action::Size(delta) => config.size = (config.size as i32 + delta).clamp(10, 64) as u32,
            Action::Opacity(value) => config.opacity = value.min(100),
            Action::TextOpacity(value) => config.text_opacity = value.clamp(10, 100),
            Action::AutoColor => config.auto_color = !config.auto_color,
            Action::Topmost => config.topmost = !config.topmost,
            Action::AutoTurn => config.auto_turn = !config.auto_turn,
            Action::Speed(delta) => {
                config.speed = (config.speed as i32 + delta).clamp(100, 1200) as u32
            }
            Action::SmartBreak => config.smart_break = !config.smart_break,
            Action::ClickThrough => config.click_through = !config.click_through,
            Action::Snap => config.snap = !config.snap,
            Action::SaveScene(index) => {
                let saved = self
                    .reader
                    .update(cx, |reader, window, _| {
                        let Some(rect) = native::window_rect(native::hwnd(window)) else {
                            return false;
                        };
                        reader.settings.scenes[index] = Some(Scene::capture(&config, Some(rect)));
                        reader.save(window).is_ok()
                    })
                    .unwrap_or(false);
                if saved {
                    self.notice =
                        Some(format!("已保存{}预设", ["终端", "编辑器", "浏览器"][index]));
                } else {
                    self.error = Some("无法保存预设".into());
                }
                return;
            }
            Action::LoadScene(index) => {
                let Ok(reader) = self.reader.read(cx) else {
                    return;
                };
                let scene = reader.settings.scenes[index]
                    .clone()
                    .unwrap_or_else(|| Scene::preset(index));
                scene.apply(&mut config);
                let height = config.line_height() * [1., 2., 6.][index] + 6.;
                self.error =
                    self.reader
                        .update(cx, |reader, window, cx| {
                            if !scene.rect.is_some_and(|rect| {
                                native::restore_rect(native::hwnd(window), rect)
                            }) {
                                window.resize(size(window.viewport_size().width, px(height)));
                            }
                            reader.configure(config, window, cx)
                        })
                        .ok()
                        .flatten();
                self.notice = Some(format!("已应用{}预设", ["终端", "编辑器", "浏览器"][index]));
                native::topmost(hwnd, true);
                return;
            }
            Action::OneLine => {
                let _ = self.reader.update(cx, |_, window, _| {
                    window.resize(size(
                        window.viewport_size().width,
                        px(config.line_height() + 6.),
                    ));
                });
                return;
            }
            Action::Read => {
                if self
                    .reader
                    .read(cx)
                    .is_ok_and(|reader| reader.settings.last.is_none())
                {
                    return self.choose(cx);
                }
                let _ = self
                    .reader
                    .update(cx, |reader, window, _| reader.show(window, true));
                window.remove_window();
                return;
            }
            Action::Record(_) => unreachable!(),
        }
        self.apply(config, cx);
        native::topmost(hwnd, true);
    }

    fn choose(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择小说".into()),
        });
        cx.spawn(async move |panel, cx| {
            let path = match paths.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => return,
                _ => None,
            };
            let result = cx
                .background_executor()
                .spawn(async move {
                    let path = path.ok_or_else(|| "无法选择文件".to_string())?;
                    let text = load_text(&path)?;
                    Ok::<_, String>((path, text))
                })
                .await;
            let _ = panel.update(cx, |panel, cx| {
                match result {
                    Ok((path, text)) => {
                        let _ = panel.reader.update(cx, |reader, window, cx| {
                            reader.open(path, text);
                            reader.show(window, true);
                            let _ = reader.save(window);
                            cx.notify();
                        });
                        panel.error = None;
                    }
                    Err(error) => panel.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn load_text(path: &std::path::Path) -> Result<String, String> {
    let text =
        book::load(path).map_err(|_| "无法读取，请选择 UTF-8、GBK 或 UTF-16 文本".to_string())?;
    if text.trim().is_empty() || text.contains('\0') {
        return Err("请选择非空的纯文本小说".into());
    }
    Ok(text)
}

fn find<T: 'static>(cx: &App) -> Option<WindowHandle<T>> {
    cx.windows()
        .into_iter()
        .find_map(|handle| handle.downcast())
}

fn open_panel(cx: &mut App, error: Option<String>) {
    if let Some(panel) = find::<Panel>(cx) {
        let _ = panel.update(cx, |_, window, _| window.activate_window());
        return;
    }
    let Some(reader) = find::<Reader>(cx) else {
        return;
    };
    let _ = reader.update(cx, |reader, _, _| {
        reader.panel_open = true;
        reader.auto_timer = None;
    });
    let bounds = Bounds::centered(None, size(px(748.), px(560.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("浮页 · 阅读设置".into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(350.), px(340.))),
            ..Default::default()
        },
        move |window, cx| {
            native::topmost(native::hwnd(window), true);
            let focus = cx.focus_handle();
            focus.focus(window);
            cx.new(|_| Panel {
                section: Section::Reading,
                directory: None,
                reader,
                focus,
                recording: None,
                notice: None,
                error,
            })
        },
    )
    .expect("无法创建设置窗口");
}

fn main() {
    Application::new().run(|cx| start(cx, Settings::load()));
}

fn start(cx: &mut App, mut settings: Settings) {
    let mut error = None;
    let (mut hotkeys, page_events) = {
        let (sender, receiver) = async_channel::unbounded();
        cx.spawn(async move |cx| {
            while let Ok(index) = receiver.recv().await {
                let _ = cx.update(|cx| {
                    if index == 3 {
                        return open_panel(cx, None);
                    }
                    if let Some(reader) = find::<Reader>(cx) {
                        let _ = reader.update(cx, |reader, window, cx| match index {
                            0 | 1 => reader.turn(index == 1, window, cx),
                            2 => reader.show(window, !reader.visible),
                            frame::HIDE => reader.show(window, false),
                            _ => {}
                        });
                    }
                });
            }
        })
        .detach();
        (Hotkeys::new(sender.clone()), sender)
    };
    if let Err(message) = hotkeys.set(&settings.config.keys) {
        error = Some(message);
    }
    let current = settings
        .last
        .take()
        .and_then(|path| match load_text(&path) {
            Ok(text) => Some((path, text)),
            Err(message) => {
                error = Some(message);
                None
            }
        });
    let show_panel = current.is_none() || error.is_some();
    let bounds = settings
        .bounds
        .map(|[left, top, width, height]| {
            Bounds::new(
                point(px(left), px(top)),
                size(
                    px(width.max(128.)),
                    px(height.max(settings.config.line_height() + 6.)),
                ),
            )
        })
        .filter(|bounds| {
            cx.displays()
                .iter()
                .any(|display| display.bounds().contains(&bounds.center()))
        })
        .unwrap_or_else(|| Bounds::centered(None, size(px(660.), px(132.)), cx));
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            window_min_size: Some(size(px(128.), px(21.))),
            ..Default::default()
        },
        move |window, cx| {
            window.set_window_title("浮页");
            frame::install(native::hwnd(window), page_events);
            if let Some(events) = tray::install(native::hwnd(window)) {
                cx.spawn(async move |cx| {
                    while let Ok(command) = events.recv().await {
                        let _ = cx.update(|cx| match command {
                            tray::Command::Settings => open_panel(cx, None),
                            tray::Command::ClickThrough
                            | tray::Command::AutoTurn
                            | tray::Command::AutoColor => {
                                if let Some(reader) = find::<Reader>(cx) {
                                    let error = reader
                                        .update(cx, |reader, window, cx| {
                                            let mut config = reader.settings.config.clone();
                                            if matches!(command, tray::Command::ClickThrough) {
                                                config.click_through = !config.click_through;
                                            } else if matches!(command, tray::Command::AutoColor) {
                                                config.auto_color = !config.auto_color;
                                            } else {
                                                config.auto_turn = !config.auto_turn;
                                            }
                                            reader.configure(config, window, cx)
                                        })
                                        .ok()
                                        .flatten();
                                    if let Some(panel) = find::<Panel>(cx) {
                                        let _ = panel.update(cx, |panel, _, cx| {
                                            panel.error = error;
                                            panel.notice = None;
                                            cx.notify();
                                        });
                                    } else if error.is_some() {
                                        open_panel(cx, error);
                                    }
                                }
                            }
                            tray::Command::Toggle => {
                                if let Some(reader) = find::<Reader>(cx) {
                                    let _ = reader.update(cx, |reader, window, _| {
                                        reader.show(window, !reader.visible)
                                    });
                                }
                            }
                            tray::Command::Quit => {
                                tray::remove();
                                cx.quit();
                            }
                        });
                    }
                })
                .detach();
            }
            let config = &mut settings.config;
            config.click_through &= tray::available();
            if !frame::configure(native::hwnd(window), config.click_through, config.snap) {
                config.click_through = false;
                config.snap = false;
            }
            tray::sync(config);
            native::topmost(native::hwnd(window), config.topmost);
            let focus = cx.focus_handle();
            focus.focus(window);
            cx.new(|cx| {
                cx.observe_window_bounds(window, |reader: &mut Reader, window, cx| {
                    reader.remember_bounds(window);
                    if reader.auto_timer.take().is_some() {
                        cx.notify();
                    }
                    reader.pending_save = Some(cx.spawn(async move |reader, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(300))
                            .await;
                        let _ = reader.update(cx, |reader, _| reader.settings.save());
                    }));
                })
                .detach();
                cx.on_release(|reader, _| {
                    tray::remove();
                    let _ = reader.settings.save();
                })
                .detach();
                let mut reader = Reader {
                    settings,
                    book: INTRO.into(),
                    chapters: Vec::new(),
                    pager: Pager::default(),
                    focus,
                    hotkeys,
                    visible: true,
                    pending_save: None,
                    auto_timer: None,
                    color_task: None,
                    sampled_color: None,
                    panel_open: false,
                };
                reader
                    .pager
                    .set_smart_break(reader.settings.config.smart_break);
                if let Some((path, text)) = current {
                    reader.open(path, text);
                }
                reader
            })
        },
    )
    .expect("无法创建阅读窗口");
    cx.on_window_closed(|cx| {
        if let Some(reader) = find::<Reader>(cx) {
            let _ = reader.update(cx, |reader, window, cx| {
                reader.panel_open = false;
                let _ = reader.hotkeys.set(&reader.settings.config.keys);
                reader.show(window, true);
                cx.notify();
            });
        } else {
            cx.quit();
        }
    })
    .detach();
    if show_panel {
        open_panel(cx, error);
    }
}

#[::core::prelude::v1::test]
#[ignore = "requires an interactive Windows desktop"]
fn window_smoke() {
    use std::time::Duration;
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    struct Background(u32);
    impl Render for Background {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().bg(rgb(self.0))
        }
    }
    let passed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let result = passed.clone();
    Application::new().run(move |cx| {
        let mut settings = Settings::default();
        settings.config.keys = Default::default();
        start(cx, settings);
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let panel = cx.update(|cx| find::<Panel>(cx).unwrap()).unwrap();
            for (width, height) in [(350., 340.), (748., 560.)] {
                panel
                    .update(cx, |_, window, _| {
                        window.resize(size(px(width), px(height)))
                    })
                    .unwrap();
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                for section in [
                    Section::Reading,
                    Section::Appearance,
                    Section::Scenes,
                    Section::Shortcuts,
                ] {
                    panel
                        .update(cx, |panel, window, cx| {
                            assert_eq!(window.viewport_size().width < px(660.), width < 660.);
                            panel.act(Action::Navigate(section), window, cx);
                            assert_eq!(panel.section, section);
                            assert_eq!(section.next(false).next(true), section);
                        })
                        .unwrap();
                    cx.background_executor()
                        .timer(Duration::from_millis(110))
                        .await;
                }
                panel
                    .update(cx, |panel, window, cx| {
                        panel.act(Action::Record(1), window, cx);
                        assert_eq!(panel.recording, Some(1));
                        panel.act(Action::Navigate(Section::Reading), window, cx);
                        assert!(panel.recording.is_none());
                        assert!(panel.error.is_none());
                    })
                    .unwrap();
            }
            cx.update(|cx| {
                let panel = find::<Panel>(cx).unwrap();
                panel
                    .update(cx, |panel, window, cx| {
                        eprintln!("panel: {:?}, {:?}", window.viewport_size(), panel.error);
                        panel
                            .reader
                            .update(cx, |reader, window, cx| {
                                let mut config = reader.settings.config.clone();
                                config.opacity = 100;
                                config.auto_color = true;
                                config.bg = 0xffffff;
                                config.fg = 0x396235;
                                reader.configure(config.clone(), window, cx);
                                assert_eq!(reader.text_color(window, cx), 0);
                                config.bg = 0;
                                reader.configure(config, window, cx);
                                assert_eq!(reader.text_color(window, cx), 0xffffff);
                            })
                            .unwrap();
                        panel.act(Action::AutoColor, window, cx);
                        panel
                            .reader
                            .update(cx, |reader, window, cx| {
                                assert_eq!(reader.text_color(window, cx), 0x396235);
                            })
                            .unwrap();
                        panel.act(Action::AutoColor, window, cx);
                        panel.act(Action::Opacity(0), window, cx);
                        panel
                            .reader
                            .update(cx, |reader, window, cx| {
                                reader.text_color(window, cx);
                                assert!(reader.color_task.is_some());
                            })
                            .unwrap();
                        panel.act(Action::AutoColor, window, cx);
                        panel
                            .reader
                            .update(cx, |reader, window, cx| {
                                assert_eq!(reader.text_color(window, cx), 0x396235);
                                assert!(reader.color_task.is_none());
                                assert!(reader.sampled_color.is_none());
                                assert!(!Settings::load().config.auto_color);
                            })
                            .unwrap();
                        panel.act(Action::AutoColor, window, cx);
                        panel.act(Action::TextOpacity(40), window, cx);
                        panel.act(Action::SaveScene(1), window, cx);
                        panel.act(Action::TextOpacity(90), window, cx);
                        panel.act(Action::LoadScene(1), window, cx);
                        assert_eq!(panel.snapshot(cx).0.text_opacity, 40);
                        panel.act(Action::ClickThrough, window, cx);
                        assert!(panel.snapshot(cx).0.click_through);
                        panel.act(Action::ClickThrough, window, cx);
                        panel.act(Action::AutoTurn, window, cx);
                        panel.act(Action::LoadScene(0), window, cx);
                    })
                    .unwrap();
            })
            .unwrap();
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            cx.update(|cx| {
                find::<Panel>(cx)
                    .unwrap()
                    .update(cx, |panel, window, cx| {
                        panel
                            .reader
                            .update(cx, |reader, window, _| {
                                assert_eq!(reader.layout(window).1, 1)
                            })
                            .unwrap();
                        panel.act(Action::LoadScene(2), window, cx);
                    })
                    .unwrap();
            })
            .unwrap();
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            cx.update(|cx| {
                find::<Panel>(cx)
                    .unwrap()
                    .update(cx, |panel, window, cx| {
                        panel
                            .reader
                            .update(cx, |reader, window, _| {
                                assert_eq!(reader.layout(window).1, 6)
                            })
                            .unwrap();
                        panel.act(Action::LoadScene(1), window, cx);
                        panel.act(Action::OneLine, window, cx);
                        panel
                            .reader
                            .update(cx, |reader, _, cx| {
                                reader
                                    .open("示例.txt".into(), "第一章 晨\n甲\n第二章 夜\n乙".into());
                                cx.notify();
                            })
                            .unwrap();
                        panel.act(Action::Directory, window, cx);
                        assert!(panel.directory.is_some());
                    })
                    .unwrap();
            })
            .unwrap();
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            cx.update(|cx| {
                find::<Panel>(cx)
                    .unwrap()
                    .update(cx, |panel, window, cx| {
                        panel.act(Action::Jump(1), window, cx)
                    })
                    .unwrap();
                let reader = find::<Reader>(cx).unwrap();
                reader
                    .update(cx, |reader, window, cx| {
                        eprintln!("reader: {:?}", window.viewport_size());
                        assert_eq!(reader.layout(window).1, 1);
                        assert_eq!(reader.settings.config.opacity, 0);
                        assert_eq!(reader.settings.config.text_opacity, 40);
                        assert_eq!(reader.current_chapter(), 1);
                        assert!(reader.settings.config.auto_turn);
                        let start = reader.pager.position();
                        reader.turn(true, window, cx);
                        assert!(reader.pager.position() > start);
                        reader.turn(false, window, cx);
                        assert_eq!(reader.pager.position(), start);
                        let hwnd = native::hwnd(window) as _;
                        frame::verify_regions(hwnd);
                        reader.show(window, false);
                        assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
                        reader.show(window, true);
                        assert_ne!(unsafe { IsWindowVisible(hwnd) }, 0);
                    })
                    .unwrap();
            })
            .unwrap();
            let start = cx
                .update(|cx| {
                    find::<Reader>(cx)
                        .unwrap()
                        .read(cx)
                        .unwrap()
                        .pager
                        .position()
                })
                .unwrap();
            let click_wait = Duration::from_millis(
                150 + u64::from(unsafe {
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime()
                }),
            );
            for (forward, offset, advanced) in
                [(true, 50, false), (true, 0, true), (false, 0, false)]
            {
                cx.update(|cx| {
                    find::<Reader>(cx)
                        .unwrap()
                        .update(cx, |_, window, _| {
                            frame::test_click(native::hwnd(window) as _, forward, offset);
                        })
                        .unwrap();
                })
                .unwrap();
                cx.background_executor()
                    .timer(if offset == 0 {
                        click_wait
                    } else {
                        Duration::from_millis(100)
                    })
                    .await;
                cx.update(|cx| {
                    let reader = find::<Reader>(cx).unwrap().read(cx).unwrap();
                    if advanced {
                        assert!(reader.pager.position() > start);
                    } else {
                        assert_eq!(reader.pager.position(), start);
                    }
                })
                .unwrap();
            }
            cx.update(|cx| {
                find::<Reader>(cx)
                    .unwrap()
                    .update(cx, |_, window, _| {
                        frame::test_double_click(native::hwnd(window) as _);
                    })
                    .unwrap();
            })
            .unwrap();
            for visible in [false, true] {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                cx.update(|cx| {
                    let reader = find::<Reader>(cx).unwrap();
                    reader
                        .update(cx, |reader, window, _| {
                            assert_eq!(reader.visible, visible);
                            assert_eq!(
                                unsafe { IsWindowVisible(native::hwnd(window) as _) } != 0,
                                visible
                            );
                            assert_eq!(reader.pager.position(), start);
                        })
                        .unwrap();
                    if !visible {
                        tray::test_click();
                    }
                })
                .unwrap();
            }
            let position = cx
                .update(|cx| {
                    let reader = find::<Reader>(cx).unwrap();
                    reader
                        .update(cx, |reader, window, _| {
                            assert!(reader.auto_timer.is_some());
                            reader.show(window, false);
                            assert!(reader.auto_timer.is_none());
                            reader.pager.position()
                        })
                        .unwrap()
                })
                .unwrap();
            cx.background_executor()
                .timer(Duration::from_millis(1150))
                .await;
            cx.update(|cx| {
                find::<Reader>(cx)
                    .unwrap()
                    .update(cx, |reader, window, _| {
                        assert_eq!(reader.pager.position(), position);
                        reader.show(window, true);
                    })
                    .unwrap();
            })
            .unwrap();
            cx.background_executor()
                .timer(Duration::from_millis(1400))
                .await;
            cx.update(|cx| {
                let reader = find::<Reader>(cx).unwrap().read(cx).unwrap();
                assert!(reader.pager.position() > position);
                assert!(!reader.pager.has_next());
                assert!(reader.auto_timer.is_none());
                assert_eq!(reader.settings.config.opacity, 0);
                assert!(reader.color_task.is_some());
                if !contrast::desktop_active() {
                    return false;
                }
                let bounds = Bounds::centered(None, size(px(760.), px(220.)), cx);
                cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: None,
                        ..Default::default()
                    },
                    |window, cx| {
                        native::topmost(native::hwnd(window), true);
                        cx.new(|_| Background(0xffffff))
                    },
                )
                .unwrap();
                find::<Reader>(cx)
                    .unwrap()
                    .update(cx, |reader, window, _| {
                        reader.show(window, true);
                    })
                    .unwrap();
                true
            })
            .unwrap();
            for background in [0xffffff, 0] {
                if !contrast::desktop_active()
                    || !cx.update(|cx| find::<Background>(cx).is_some()).unwrap()
                {
                    eprintln!("Desktop inactive, skipping live black/white window check");
                    break;
                }
                cx.update(|cx| {
                    find::<Background>(cx)
                        .unwrap()
                        .update(cx, |view, _, cx| {
                            view.0 = background;
                            cx.notify();
                        })
                        .unwrap();
                })
                .unwrap();
                cx.background_executor()
                    .timer(Duration::from_millis(950))
                    .await;
                let observed = cx
                    .update(|cx| {
                        use windows_sys::Win32::{
                            Foundation::POINT, UI::WindowsAndMessaging::WindowFromPoint,
                        };
                        let bottom = find::<Background>(cx)
                            .unwrap()
                            .update(cx, |_, window, _| native::hwnd(window))
                            .unwrap();
                        find::<Reader>(cx)
                            .unwrap()
                            .update(cx, |reader, window, _| {
                                let top = native::hwnd(window);
                                let [left, upper, right, lower] = native::window_rect(top).unwrap();
                                let center = POINT {
                                    x: (left + right) / 2,
                                    y: (upper + lower) / 2,
                                };
                                let above = POINT {
                                    x: center.x,
                                    y: upper - 15,
                                };
                                let visible = unsafe {
                                    WindowFromPoint(center) as isize == top
                                        && WindowFromPoint(above) as isize == bottom
                                };
                                visible.then_some(reader.sampled_color)
                            })
                            .unwrap()
                    })
                    .unwrap();
                let Some(color) = observed else {
                    eprintln!("Test windows occluded, skipping live black/white window check");
                    break;
                };
                assert_eq!(color, Some(0xffffff ^ background));
            }
            cx.update(|cx| {
                tray::remove();
                result.store(true, std::sync::atomic::Ordering::Relaxed);
                cx.quit();
            })
            .unwrap();
        })
        .detach();
    });
    assert!(passed.load(std::sync::atomic::Ordering::Relaxed));
}
