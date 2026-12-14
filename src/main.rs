#![cfg_attr(not(test), windows_subsystem = "windows")]

mod book;
mod chapters;
mod frame;
mod native;
mod panel;
mod settings;
mod tray;

use book::Pager;
use gpui::{prelude::*, *};
use native::Hotkeys;
use panel::Action;
use settings::{Config, Settings};
use std::path::PathBuf;

const INTRO: &str =
    "浮页　右键打开设置，选择本地 TXT 小说。\n拖动文字移动窗口，拖动边缘调整大小，滚轮翻页。";

struct Reader {
    settings: Settings,
    book: String,
    chapters: Vec<chapters::Chapter>,
    pager: Pager,
    focus: FocusHandle,
    hotkeys: Hotkeys,
    visible: bool,
    pending_save: Option<Task<()>>,
}

impl Reader {
    fn current_chapter(&self) -> usize {
        self.chapters
            .partition_point(|chapter| chapter.offset <= self.pager.position())
            .saturating_sub(1)
    }

    fn open(&mut self, path: PathBuf, text: String) {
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

    fn show(&mut self, window: &Window, visible: bool) {
        self.visible = visible;
        native::show(native::hwnd(window), visible);
        if visible {
            native::topmost(native::hwnd(window), self.settings.config.topmost);
        }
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
            let _ = self.save(window);
            cx.notify();
        }
    }
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let config = &self.settings.config;
        let (width, rows) = self.layout(window);
        let ranges = self
            .pager
            .page(&self.book, width, rows, Self::measure(config, window));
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
                        (config.fg << 8) | (config.text_opacity as u32 * 255 / 100),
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
    directory: Option<UniformListScrollHandle>,
    reader: WindowHandle<Reader>,
    focus: FocusHandle,
    recording: Option<usize>,
    error: Option<String>,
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
                let old = &reader.settings.config;
                if old.family != config.family || old.size != config.size {
                    reader.pager.invalidate_layout();
                    let viewport = window.viewport_size();
                    if viewport.height < px(config.line_height() + 6.) {
                        window.resize(size(viewport.width, px(config.line_height() + 6.)));
                    }
                }
                if old.topmost != config.topmost {
                    native::topmost(native::hwnd(window), config.topmost);
                }
                reader.settings.config = config;
                cx.notify();
                reader
                    .save(window)
                    .err()
                    .map(|_| "无法保存设置，请检查目录权限".to_string())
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
            if event.keystroke.key == "escape" && self.directory.take().is_some() {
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
                                    config.fg = native::choose_color(hwnd, config.fg)?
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
            Action::Topmost => config.topmost = !config.topmost,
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
    let bounds = Bounds::centered(None, size(px(512.), px(600.)), cx);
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
                directory: None,
                reader,
                focus,
                recording: None,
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
    let mut hotkeys = {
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
                            _ => {}
                        });
                    }
                });
            }
        })
        .detach();
        Hotkeys::new(sender)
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
            frame::install(native::hwnd(window));
            if let Some(events) = tray::install(native::hwnd(window)) {
                cx.spawn(async move |cx| {
                    while let Ok(command) = events.recv().await {
                        let _ = cx.update(|cx| match command {
                            tray::Command::Settings => open_panel(cx, None),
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
            native::topmost(native::hwnd(window), settings.config.topmost);
            let focus = cx.focus_handle();
            focus.focus(window);
            cx.new(|cx| {
                cx.observe_window_bounds(window, |reader: &mut Reader, window, cx| {
                    reader.remember_bounds(window);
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
                };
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
            let _ = reader.update(cx, |reader, window, _| {
                let _ = reader.hotkeys.set(&reader.settings.config.keys);
                reader.show(window, true);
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
    let passed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let result = passed.clone();
    Application::new().run(move |cx| {
        start(cx, Settings::default());
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            cx.update(|cx| {
                let panel = find::<Panel>(cx).unwrap();
                panel
                    .update(cx, |panel, window, cx| {
                        eprintln!("panel: {:?}, {:?}", window.viewport_size(), panel.error);
                        panel.act(Action::Opacity(0), window, cx);
                        panel.act(Action::TextOpacity(40), window, cx);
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
                tray::test_click();
            })
            .unwrap();
            for visible in [false, true] {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                cx.update(|cx| {
                    let reader = find::<Reader>(cx).unwrap();
                    assert_eq!(reader.read(cx).unwrap().visible, visible);
                    if !visible {
                        tray::test_click();
                    }
                })
                .unwrap();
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
