use crate::{Config, Panel};
use gpui::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px, rgb,
};

const CANVAS: u32 = 0xf8f7f2;
const PAPER: u32 = 0xfffefa;
const INK: u32 = 0x243a31;
const MUTED: u32 = 0x5e6e65;
const BORDER: u32 = 0xe0e4da;
const GREEN: u32 = 0x265644;
const GREEN_HOVER: u32 = 0x316b54;
const TINT: u32 = 0xe9f0e7;
const ERROR: u32 = 0xa23838;

#[derive(Clone, Copy)]
pub enum Action {
    Open,
    Directory,
    Jump(usize),
    Font,
    Size(i32),
    Foreground,
    Background,
    TextOpacity(u8),
    Opacity(u8),
    Topmost,
    OneLine,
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
    let mark = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .size(px(34.))
        .rounded(px(9.))
        .bg(rgb(GREEN))
        .child(div().w(px(15.)).h(px(2.)).bg(rgb(0xeef2de)))
        .child(div().w(px(15.)).h(px(2.)).bg(rgb(0xeef2de)))
        .child(div().w(px(9.)).h(px(2.)).bg(rgb(0xa7c6a9)));

    div()
        .flex()
        .flex_col()
        .gap(px(13.))
        .child(
            div().flex().items_center().gap(px(9.)).child(mark).child(
                div()
                    .text_size(px(25.))
                    .line_height(px(32.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("浮页"),
            ),
        )
        .child(
            container()
                .min_h(px(64.))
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
                .child(
                    control("open", "选择小说", ButtonStyle::Soft, Action::Open, cx)
                        .flex_shrink_0(),
                ),
        )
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
            "文字色",
            color_control("foreground", config.fg, Action::Foreground, cx),
        ),
        field(
            "背景色",
            color_control("background", config.bg, Action::Background, cx),
        ),
        narrow,
    );
    let track = div()
        .flex()
        .items_center()
        .w(px(25.))
        .h(px(14.))
        .px(px(2.))
        .rounded(px(8.))
        .bg(rgb(if config.topmost { GREEN } else { 0xa7afa7 }))
        .child(div().size(px(10.)).rounded_full().bg(rgb(0xffffff)));
    let switch = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(if config.topmost { "开启" } else { "关闭" })
        .child(if config.topmost {
            track.justify_end()
        } else {
            track.justify_start()
        });
    let behavior = field_pair(
        field(
            "窗口置顶",
            control("topmost", switch, ButtonStyle::Plain, Action::Topmost, cx),
        ),
        field(
            "阅读窗口",
            control(
                "one-line",
                "收为一行",
                ButtonStyle::Plain,
                Action::OneLine,
                cx,
            ),
        ),
        narrow,
    );

    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(title("外观"))
        .child(
            container()
                .flex()
                .flex_col()
                .gap(px(7.))
                .px(px(13.))
                .py(px(11.))
                .child(typography)
                .child(colors)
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
                ))
                .child(behavior),
        )
}

fn shortcuts(
    config: &Config,
    recording: Option<usize>,
    narrow: bool,
    cx: &Context<Panel>,
) -> impl IntoElement {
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
                .child(title("快捷键"))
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
                .gap(px(7.))
                .px(px(13.))
                .py(px(11.))
                .child(field_pair(
                    shortcut(0, "previous", "上一页"),
                    shortcut(1, "next", "下一页"),
                    narrow,
                ))
                .child(field_pair(
                    shortcut(2, "visibility", "显示 / 隐藏"),
                    shortcut(3, "settings", "打开设置"),
                    narrow,
                )),
        )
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
        let narrow = window.viewport_size().width < px(408.);
        let gutter = if narrow { px(14.) } else { px(23.) };
        let (status, status_color) = if let Some(error) = &self.error {
            (error.clone(), ERROR)
        } else if self.recording.is_some() {
            ("等待按键组合…".to_owned(), GREEN)
        } else if book == "未选择小说" {
            ("选择 TXT 小说后即可开始".to_owned(), MUTED)
        } else {
            ("下次打开将从当前进度继续".to_owned(), MUTED)
        };

        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(CANVAS))
            .text_color(rgb(INK))
            .font_family("Microsoft YaHei UI")
            .text_size(px(13.))
            .line_height(px(18.))
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(13.))
                            .px(gutter)
                            .pt(px(15.))
                            .pb(px(12.))
                            .child(masthead(&book, cx))
                            .child(appearance(&config, narrow, cx))
                            .child(shortcuts(&config, self.recording, narrow, cx)),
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
                        control("read", "开始阅读", ButtonStyle::Primary, Action::Read, cx)
                            .flex_shrink_0()
                            .h(px(36.))
                            .px(px(17.)),
                    ),
            )
    }
}
