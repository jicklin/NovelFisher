use crate::{Config, Panel};
use gpui::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px, rgb, rgba,
};

const CANVAS: u32 = 0xf8faf8;
const PAPER: u32 = 0xffffff;
const INK: u32 = 0x19342e;
const MUTED: u32 = 0x576c65;
const BORDER: u32 = 0xdde6e0;
const GREEN: u32 = 0x17614e;
const GREEN_HOVER: u32 = 0x237760;
const TINT: u32 = 0xe2f1e9;
const RAIL: u32 = 0xeff4ef;
const ERROR: u32 = 0xa23838;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Reading,
    Appearance,
    Scenes,
    Shortcuts,
}

impl Section {
    const ALL: [Self; 4] = [
        Self::Reading,
        Self::Appearance,
        Self::Scenes,
        Self::Shortcuts,
    ];

    pub fn next(self, reverse: bool) -> Self {
        let count = Self::ALL.len();
        Self::ALL[(self as usize + if reverse { count - 1 } else { 1 }) % count]
    }

    fn name(self) -> &'static str {
        match self {
            Self::Reading => "阅读设置",
            Self::Appearance => "文字外观",
            Self::Scenes => "场景预设",
            Self::Shortcuts => "快捷键",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Reading => "\u{e736}",
            Self::Appearance => "\u{e8d2}",
            Self::Scenes => "\u{e7f4}",
            Self::Shortcuts => "\u{e765}",
        }
    }
}

#[derive(Clone, Copy)]
pub enum Action {
    Navigate(Section),
    Open,
    Directory,
    Jump(usize),
    Font,
    Size(i32),
    Foreground,
    AutoColor,
    Background,
    TextOpacity(u8),
    Opacity(u8),
    Topmost,
    OneLine,
    AutoTurn,
    Speed(i32),
    Snap,
    ClickThrough,
    SmartBreak,
    SaveScene(usize),
    LoadScene(usize),
    Record(usize),
    Read,
}

#[derive(Clone, Copy)]
enum ButtonStyle {
    Plain,
    Soft,
    Primary,
}

fn control(
    id: &'static str,
    content: impl IntoElement,
    style: ButtonStyle,
    action: Action,
    cx: &Context<Panel>,
) -> Stateful<Div> {
    let (base, border, text, hover, pressed) = match style {
        ButtonStyle::Plain => (PAPER, BORDER, INK, 0xf0f3eb, TINT),
        ButtonStyle::Soft => (TINT, TINT, GREEN, 0xddebdc, 0xd0e4d0),
        ButtonStyle::Primary => (GREEN, GREEN, 0xffffff, GREEN_HOVER, 0x204b3a),
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(31.))
        .px(px(10.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgb(border))
        .bg(rgb(base))
        .text_color(rgb(text))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover)))
        .active(move |style| style.bg(rgb(pressed)))
        .on_click(cx.listener(move |panel, _, window, cx| panel.act(action, window, cx)))
        .child(content)
}

fn title(text: &'static str) -> Div {
    div()
        .text_size(px(14.))
        .line_height(px(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn navigation(current: Section, compact: bool, cx: &Context<Panel>) -> Div {
    let rail = div()
        .flex()
        .flex_shrink_0()
        .bg(rgb(RAIL))
        .border_color(rgb(BORDER));
    let rail = if compact {
        rail.w_full().border_b_1().p(px(8.)).gap(px(3.))
    } else {
        rail.flex_col()
            .w(px(164.))
            .h_full()
            .border_r_1()
            .px(px(12.))
            .pt(px(23.))
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .pl(px(11.))
                    .mb(px(20.))
                    .child(
                        div()
                            .size(px(34.))
                            .rounded(px(10.))
                            .bg(rgb(GREEN))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(2.))
                            .child(
                                div()
                                    .w(px(9.))
                                    .h(px(15.))
                                    .rounded_tl(px(3.))
                                    .rounded_br(px(3.))
                                    .bg(rgb(0xf5fbf5)),
                            )
                            .child(
                                div()
                                    .w(px(9.))
                                    .h(px(15.))
                                    .rounded_tr(px(3.))
                                    .rounded_bl(px(3.))
                                    .bg(rgb(0xb9e1c8)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(22.))
                            .line_height(px(32.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("浮页"),
                    ),
            )
    };
    rail.children(Section::ALL.map(|section| {
        let selected = current == section;
        let item = div()
            .id(("section", section as usize))
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .rounded(px(8.))
            .whitespace_nowrap()
            .bg(rgb(if selected { GREEN } else { RAIL }))
            .text_color(rgb(if selected { PAPER } else { MUTED }))
            .font_weight(if selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .hover(move |style| style.bg(rgb(if selected { GREEN_HOVER } else { 0xe1eae3 })))
            .on_click(cx.listener(move |panel, _, window, cx| {
                panel.act(Action::Navigate(section), window, cx)
            }));
        if compact {
            item.h(px(34.))
                .flex_1()
                .justify_center()
                .text_size(px(12.))
                .child(section.name())
        } else {
            item.h(px(42.))
                .px(px(14.))
                .text_size(px(14.))
                .child(
                    div()
                        .font_family("Segoe MDL2 Assets")
                        .text_size(px(16.))
                        .child(section.icon()),
                )
                .child(section.name())
        }
    }))
}

fn label(text: &'static str) -> Div {
    div()
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_size(px(13.))
        .text_color(rgb(MUTED))
        .child(text)
}

fn container() -> Div {
    div()
        .w_full()
        .bg(rgb(PAPER))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(12.))
}

fn field(caption: &'static str, content: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .min_w(px(0.))
        .min_h(px(31.))
        .gap(px(8.))
        .child(label(caption))
        .child(content)
}

fn field_pair(left: Div, right: Div, narrow: bool) -> Div {
    let pair = div().flex().w_full();
    if narrow {
        pair.flex_col().gap(px(7.)).child(left).child(right)
    } else {
        pair.gap(px(20.)).child(left.flex_1()).child(right.flex_1())
    }
}

fn color_control(
    id: &'static str,
    color: u32,
    action: Action,
    cx: &Context<Panel>,
) -> Stateful<Div> {
    let contents = div()
        .flex()
        .items_center()
        .gap(px(7.))
        .child(
            div()
                .size(px(14.))
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(color)),
        )
        .child(div().text_size(px(11.)).child(format!("#{color:06X}")));
    control(id, contents, ButtonStyle::Plain, action, cx)
}

fn toggle(id: &'static str, enabled: bool, action: Action, cx: &Context<Panel>) -> Stateful<Div> {
    let track = div()
        .flex()
        .items_center()
        .w(px(38.))
        .h(px(22.))
        .px(px(3.))
        .rounded_full()
        .bg(rgb(if enabled { GREEN } else { 0xa1aea9 }))
        .child(div().size(px(16.)).rounded_full().bg(rgb(PAPER)));
    div()
        .id(id)
        .h(px(34.))
        .flex()
        .items_center()
        .gap(px(7.))
        .cursor_pointer()
        .text_size(px(12.))
        .text_color(rgb(if enabled { GREEN } else { MUTED }))
        .hover(|style| style.text_color(rgb(INK)))
        .child(if enabled { "开" } else { "关" })
        .child(if enabled {
            track.justify_end()
        } else {
            track.justify_start()
        })
        .on_click(cx.listener(move |panel, _, window, cx| panel.act(action, window, cx)))
}

fn hint(text: &'static str) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(rgb(MUTED))
        .child(text)
}

fn masthead(book: &str, cx: &Context<Panel>) -> impl IntoElement {
    let (book_title, progress) = book
        .rsplit_once(" · ")
        .filter(|(_, progress)| {
            progress
                .strip_suffix('%')
                .and_then(|number| number.parse::<u8>().ok())
                .is_some()
        })
        .map_or((book, None), |(title, progress)| (title, Some(progress)));
    container()
        .min_h(px(72.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .px(px(13.))
        .py(px(9.))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(MUTED))
                        .child("当前小说"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .min_w(px(0.))
                        .child(
                            div()
                                .min_w(px(0.))
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(book_title.to_owned()),
                        )
                        .children(progress.map(|progress| {
                            div()
                                .flex_shrink_0()
                                .px(px(5.))
                                .rounded(px(4.))
                                .bg(rgb(TINT))
                                .text_size(px(11.))
                                .text_color(rgb(GREEN))
                                .child(progress.to_owned())
                        })),
                ),
        )
        .child(
            control(
                "directory",
                "目录",
                ButtonStyle::Plain,
                Action::Directory,
                cx,
            )
            .flex_shrink_0(),
        )
        .child(control("open", "选择小说", ButtonStyle::Soft, Action::Open, cx).flex_shrink_0())
}

fn opacity_control(
    id: &'static str,
    caption: &'static str,
    opacity: u8,
    minimum: u8,
    action: fn(u8) -> Action,
    cx: &Context<Panel>,
) -> Div {
    let segments = (minimum..=100).step_by(10).map(|value| {
        let fill = if value == opacity {
            GREEN
        } else if value < opacity {
            0x8fa99a
        } else {
            0xe1e7de
        };
        div()
            .id((id, usize::from(value)))
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .min_w(px(0.))
            .h(px(24.))
            .rounded(px(3.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(TINT)))
            .on_click(cx.listener(move |panel, _, window, cx| {
                panel.act(action(value), window, cx);
            }))
            .child(
                div()
                    .w_full()
                    .h(px(if value == opacity { 9. } else { 5. }))
                    .rounded(px(3.))
                    .bg(rgb(fill)),
            )
    });

    field(
        caption,
        div()
            .flex()
            .items_center()
            .justify_end()
            .flex_1()
            .min_w(px(0.))
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .max_w(px(240.))
                    .min_w(px(0.))
                    .gap(px(3.))
                    .children(segments),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_right()
                    .w(px(35.))
                    .text_size(px(12.))
                    .child(format!("{opacity}%")),
            ),
    )
}

fn reading(config: &Config, narrow: bool, cx: &Context<Panel>) -> impl IntoElement {
    let speed = div()
        .flex()
        .items_center()
        .child(
            control("slower", "−", ButtonStyle::Plain, Action::Speed(-50), cx)
                .w(px(28.))
                .px(px(0.)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(66.))
                .whitespace_nowrap()
                .text_size(px(12.))
                .child(format!("{} 字/分", config.speed)),
        )
        .child(
            control("faster", "+", ButtonStyle::Plain, Action::Speed(50), cx)
                .w(px(28.))
                .px(px(0.)),
        );

    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(title("翻页方式"))
        .child(
            container()
                .flex()
                .flex_col()
                .gap(px(7.))
                .px(px(13.))
                .py(px(11.))
                .child(field_pair(
                    field(
                        "自动翻页",
                        toggle("auto-turn", config.auto_turn, Action::AutoTurn, cx),
                    ),
                    field("速度", speed),
                    narrow,
                ))
                .child(hint("隐藏阅读窗或打开设置时暂停自动翻页。"))
                .child(field(
                    "单行智能断句",
                    toggle("smart-break", config.smart_break, Action::SmartBreak, cx),
                )),
        )
        .child(div().mt(px(6.)).child(title("悬浮窗口")))
        .child(
            container()
                .flex()
                .flex_col()
                .gap(px(8.))
                .px(px(14.))
                .py(px(12.))
                .child(field_pair(
                    field(
                        "窗口置顶",
                        toggle("topmost", config.topmost, Action::Topmost, cx),
                    ),
                    field("屏幕贴边", toggle("snap", config.snap, Action::Snap, cx)),
                    narrow,
                ))
                .child(field_pair(
                    field(
                        "窗口高度",
                        control(
                            "one-line",
                            "收为一行",
                            ButtonStyle::Plain,
                            Action::OneLine,
                            cx,
                        ),
                    ),
                    field(
                        "鼠标穿透",
                        toggle(
                            "click-through",
                            config.click_through,
                            Action::ClickThrough,
                            cx,
                        ),
                    ),
                    narrow,
                ))
                .child(hint(
                    "按住 Shift 拖动可临时取消贴边。右键托盘图标可解除穿透。",
                )),
        )
}

fn preview(config: &Config) -> Div {
    let sample = |base: u32| {
        let mix = |shift: u32| {
            let weight = u32::from(config.opacity);
            let under = (base >> shift) & 255;
            let over = (config.bg >> shift) & 255;
            ((under * (100 - weight) + over * weight) / 100) << shift
        };
        let background = mix(16) | mix(8) | mix(0);
        let foreground = if config.auto_color {
            crate::contrast::for_background(background)
        } else {
            config.fg
        };
        div()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .overflow_hidden()
            .items_center()
            .justify_center()
            .px(px(10.))
            .h(px((config.line_height() + 20.).max(70.)))
            .bg(rgb(background))
            .text_color(rgba(
                (foreground << 8) | (u32::from(config.text_opacity) * 255 / 100),
            ))
            .font_family(config.family.clone())
            .text_size(px(config.size as f32))
            .line_height(px(config.line_height()))
            .child(div().truncate().child("月光落在书页上。"))
    };
    container()
        .flex()
        .overflow_hidden()
        .child(sample(0xf4f5f6))
        .child(sample(0x1e2228))
}

fn appearance(config: &Config, narrow: bool, cx: &Context<Panel>) -> impl IntoElement {
    let typography = field_pair(
        field(
            "字体",
            control(
                "font",
                div().min_w(px(0.)).truncate().child(config.family.clone()),
                ButtonStyle::Plain,
                Action::Font,
                cx,
            )
            .min_w(px(0.)),
        ),
        field(
            "字号",
            div()
                .flex()
                .items_center()
                .child(
                    control("smaller", "−", ButtonStyle::Plain, Action::Size(-1), cx)
                        .w(px(28.))
                        .px(px(0.)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(42.))
                        .text_size(px(12.))
                        .child(format!("{} px", config.size)),
                )
                .child(
                    control("larger", "+", ButtonStyle::Plain, Action::Size(1), cx)
                        .w(px(28.))
                        .px(px(0.)),
                ),
        ),
        narrow,
    );
    let colors = field_pair(
        field(
            "手动文字色",
            color_control("foreground", config.fg, Action::Foreground, cx),
        ),
        field(
            "背景色",
            color_control("background", config.bg, Action::Background, cx),
        ),
        narrow,
    );
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(preview(config))
        .child(title("字体与颜色"))
        .child(
            container()
                .flex()
                .flex_col()
                .gap(px(7.))
                .px(px(13.))
                .py(px(11.))
                .child(typography)
                .child(field(
                    "底色检测",
                    toggle("auto-color", config.auto_color, Action::AutoColor, cx),
                ))
                .child(hint(
                    "开启后浅底用黑字，深底用白字。关闭后停止取色，使用手动文字色。",
                ))
                .child(colors),
        )
        .child(title("不透明度"))
        .child(
            container()
                .flex()
                .flex_col()
                .gap(px(8.))
                .px(px(14.))
                .py(px(10.))
                .child(opacity_control(
                    "text-opacity",
                    "文字不透明度",
                    config.text_opacity,
                    10,
                    Action::TextOpacity,
                    cx,
                ))
                .child(opacity_control(
                    "background-opacity",
                    "背景不透明度",
                    config.opacity,
                    0,
                    Action::Opacity,
                    cx,
                )),
        )
}

fn scenes(cx: &Context<Panel>) -> impl IntoElement {
    let presets = [
        ("终端", "apply-terminal", "save-terminal"),
        ("编辑器", "apply-editor", "save-editor"),
        ("浏览器", "apply-browser", "save-browser"),
    ];

    div()
        .flex()
        .flex_col()
        .gap(px(13.))
        .child(hint("保存当前配置会更新该场景的外观、窗口位置和尺寸。"))
        .children(
            presets
                .into_iter()
                .enumerate()
                .map(|(index, (name, apply, save))| {
                    container().px(px(14.)).py(px(19.)).child(field(
                        name,
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(control(
                                apply,
                                "应用",
                                ButtonStyle::Soft,
                                Action::LoadScene(index),
                                cx,
                            ))
                            .child(control(
                                save,
                                "保存当前配置",
                                ButtonStyle::Plain,
                                Action::SaveScene(index),
                                cx,
                            )),
                    ))
                }),
        )
}

fn shortcuts(config: &Config, recording: Option<usize>, cx: &Context<Panel>) -> impl IntoElement {
    let shortcut = |index: usize, id, caption| {
        let listening = recording == Some(index);
        let key = if listening {
            "请按键…".to_owned()
        } else if config.keys[index].is_empty() {
            "未设置".to_owned()
        } else {
            config.keys[index].clone()
        };
        field(
            caption,
            control(
                id,
                div().truncate().min_w(px(0.)).child(key),
                if listening {
                    ButtonStyle::Soft
                } else {
                    ButtonStyle::Plain
                },
                Action::Record(index),
                cx,
            )
            .min_w(px(0.))
            .text_size(px(12.)),
        )
    };

    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.))
                .child(title("全局快捷键"))
                .child(
                    div()
                        .truncate()
                        .min_w(px(0.))
                        .text_size(px(11.))
                        .text_color(rgb(MUTED))
                        .child(if recording.is_some() {
                            "Esc 取消录制"
                        } else {
                            "点击按钮录制"
                        }),
                ),
        )
        .child(
            container()
                .flex()
                .flex_col()
                .gap(px(18.))
                .p(px(18.))
                .child(shortcut(0, "previous", "上一页"))
                .child(shortcut(1, "next", "下一页"))
                .child(div().h(px(1.)).w_full().bg(rgb(BORDER)))
                .child(shortcut(2, "visibility", "显示 / 隐藏"))
                .child(shortcut(3, "settings", "打开设置")),
        )
        .child(hint(
            "点击右侧按键后输入新组合。字母或数字请搭配 Ctrl、Alt 或 Win 使用。",
        ))
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (config, book) = self.snapshot(cx);
        if let Some(scroll) = &self.directory {
            let reader = self.reader.read(cx).unwrap();
            let count = reader.chapters.len();
            let current = reader.current_chapter();
            let handle = self.reader;
            return div()
                .size_full()
                .flex()
                .flex_col()
                .bg(rgb(CANVAS))
                .p(px(18.))
                .gap(px(12.))
                .font_family("Microsoft YaHei UI")
                .text_size(px(14.))
                .text_color(rgb(INK))
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::key_down))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(format!("章节目录  ·  {} / {count}", current + 1))
                        .child(control(
                            "back",
                            "返回设置",
                            ButtonStyle::Soft,
                            Action::Directory,
                            cx,
                        )),
                )
                .child(
                    gpui::uniform_list(
                        "chapters",
                        count,
                        cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                            let reader = handle.read(cx).unwrap();
                            range
                                .map(|index| {
                                    let active = index == current;
                                    div()
                                        .id(("chapter", index))
                                        .h(px(38.))
                                        .flex()
                                        .items_center()
                                        .px(px(12.))
                                        .bg(rgb(if active { GREEN } else { PAPER }))
                                        .text_color(rgb(if active { PAPER } else { INK }))
                                        .cursor_pointer()
                                        .hover(move |style| {
                                            style.bg(rgb(if active { GREEN_HOVER } else { TINT }))
                                        })
                                        .child(
                                            div()
                                                .truncate()
                                                .child(reader.chapters[index].title.clone()),
                                        )
                                        .on_click(cx.listener(move |panel, _, window, cx| {
                                            panel.act(Action::Jump(index), window, cx)
                                        }))
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(scroll.clone())
                    .flex_1()
                    .w_full(),
                );
        }
        let width = window.viewport_size().width;
        let compact = width < px(660.);
        let narrow = width < px(490.);
        let gutter = if compact { px(15.) } else { px(26.) };
        let page = match self.section {
            Section::Reading => div()
                .flex()
                .flex_col()
                .gap(px(17.))
                .child(masthead(&book, cx))
                .child(reading(&config, narrow, cx))
                .into_any_element(),
            Section::Appearance => appearance(&config, narrow, cx).into_any_element(),
            Section::Scenes => scenes(cx).into_any_element(),
            Section::Shortcuts => shortcuts(&config, self.recording, cx).into_any_element(),
        };
        let (status, status_color) = if let Some(error) = &self.error {
            (error.clone(), ERROR)
        } else if self.recording.is_some() {
            ("等待按键组合…".to_owned(), GREEN)
        } else if let Some(notice) = &self.notice {
            (notice.clone(), GREEN)
        } else if book == "未选择小说" {
            ("选择 TXT 小说后即可开始".to_owned(), MUTED)
        } else {
            (book.clone(), MUTED)
        };
        let content = div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .flex()
            .flex_col()
            .children((!compact).then(|| {
                div()
                    .flex_shrink_0()
                    .px(gutter)
                    .pt(px(22.))
                    .pb(px(16.))
                    .text_size(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(31.))
                    .child(self.section.name())
            }))
            .child(
                div()
                    .id(("settings-scroll", self.section as usize))
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .px(gutter)
                            .pt(px(if compact { 14. } else { 0. }))
                            .pb(px(16.))
                            .child(page),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(PAPER))
                    .gap(px(11.))
                    .px(gutter)
                    .py(px(11.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .line_clamp(2)
                            .text_color(rgb(status_color))
                            .child(status),
                    )
                    .child(
                        control(
                            "read",
                            if book == "未选择小说" {
                                "选择小说"
                            } else {
                                "继续阅读"
                            },
                            ButtonStyle::Primary,
                            Action::Read,
                            cx,
                        )
                        .flex_shrink_0()
                        .h(px(36.))
                        .px(px(17.)),
                    ),
            );
        let root = div()
            .size_full()
            .flex()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .bg(rgb(CANVAS))
            .text_color(rgb(INK))
            .font_family("Microsoft YaHei UI")
            .text_size(px(14.))
            .line_height(px(20.));
        let root = if compact {
            root.flex_col()
        } else {
            root.flex_row()
        };
        root.child(navigation(self.section, compact, cx))
            .child(content)
    }
}
