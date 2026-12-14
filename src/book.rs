use std::collections::{HashMap, VecDeque};
use std::fs;
use std::ops::Range;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use encoding_rs::{Encoding, GB18030};
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

pub fn load(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("无法读取《{}》", path.display()))?;
    decode(&bytes).with_context(|| format!("无法解码《{}》", path.display()))
}

fn decode(bytes: &[u8]) -> Result<String> {
    let decoded = if let Some((encoding, bom_len)) = Encoding::for_bom(bytes) {
        encoding.decode_without_bom_handling_and_without_replacement(&bytes[bom_len..])
    } else if let Ok(utf8) = std::str::from_utf8(bytes) {
        return Ok(utf8.to_owned());
    } else {
        GB18030.decode_without_bom_handling_and_without_replacement(bytes)
    };

    decoded
        .map(|text| text.into_owned())
        .ok_or_else(|| anyhow!("文件编码无效，请使用 UTF-8、GB18030 或带 BOM 的 UTF-16 文本"))
}

#[derive(Clone, Copy, PartialEq)]
struct Layout {
    width: f32,
    rows: usize,
}

#[derive(Default)]
struct Links {
    previous: Option<usize>,
    next: Option<usize>,
    visible_end: Option<usize>,
}

struct Page {
    lines: Vec<Range<usize>>,
    next: Option<usize>,
}

#[derive(Default)]
pub struct Pager {
    position: usize,
    layout: Option<Layout>,
    links: HashMap<usize, Links>,
    rendered: Option<Page>,
    line_hint: usize,
}

impl Pager {
    pub fn position(&self) -> usize {
        self.position
    }

    pub fn seek(&mut self, text: &str, offset: usize) {
        self.invalidate_layout();

        let mut offset = offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }

        let offset = grapheme_floor(text, offset);
        self.position = visible_start(text, offset, text.len())
            .map(|(start, _)| start)
            .or_else(|| {
                text[..visible_end(text, text.len())]
                    .grapheme_indices(true)
                    .next_back()
                    .map(|(start, _)| start)
            })
            .unwrap_or(0);
    }

    pub fn invalidate_layout(&mut self) {
        self.layout = None;
        self.links.clear();
        self.rendered = None;
        self.line_hint = 24;
    }

    pub fn page(
        &mut self,
        text: &str,
        width: f32,
        rows: usize,
        mut measure: impl FnMut(&str) -> f32,
    ) -> Vec<Range<usize>> {
        let layout = self.prepare(text, width, rows);
        if let Some(rendered) = &self.rendered {
            return rendered.lines.clone();
        }

        let links = self.links.get(&self.position);
        let linked_next = links.and_then(|entry| entry.next);
        let limit = links
            .and_then(|entry| entry.visible_end.or(entry.next))
            .unwrap_or(text.len());

        let mut lines = Vec::new();
        let mut next = None;
        if let Some((mut cursor, first_visible)) = visible_start(text, self.position, limit) {
            while cursor < limit && lines.len() < layout.rows {
                let mut line = line_after(
                    text,
                    cursor,
                    limit,
                    layout,
                    &mut self.line_hint,
                    &mut measure,
                );
                if lines.is_empty() && line.end <= first_visible {
                    cursor = first_visible;
                    line = line_after(
                        text,
                        cursor,
                        limit,
                        layout,
                        &mut self.line_hint,
                        &mut measure,
                    );
                }
                cursor = after_break(text, line.end, limit);
                lines.push(line);
            }

            while lines
                .last()
                .is_some_and(|range| text[range.clone()].trim().is_empty())
            {
                lines.pop();
            }

            next = linked_next
                .or_else(|| visible_start(text, cursor, text.len()).map(|(start, _)| start));
        }

        let result = lines.clone();
        self.rendered = Some(Page { lines, next });
        result
    }

    pub fn next(&mut self) -> bool {
        let Some(next) = self.rendered.as_ref().and_then(|page| page.next) else {
            return false;
        };

        self.connect(self.position, next);
        self.position = next;
        self.rendered = None;
        true
    }

    pub fn previous(
        &mut self,
        text: &str,
        width: f32,
        rows: usize,
        mut measure: impl FnMut(&str) -> f32,
    ) -> bool {
        let layout = self.prepare(text, width, rows);
        if let Some(previous) = self
            .links
            .get(&self.position)
            .and_then(|entry| entry.previous)
        {
            self.position = previous;
            self.rendered = None;
            return true;
        }

        let visible_end = visible_end(text, self.position);
        if visible_end == 0 {
            return false;
        }

        let previous = previous_start(text, visible_end, layout, self.line_hint, &mut measure);
        self.connect(previous, self.position);
        self.links.entry(previous).or_default().visible_end = Some(visible_end);
        self.position = previous;
        self.rendered = None;
        true
    }

    fn prepare(&mut self, text: &str, width: f32, rows: usize) -> Layout {
        if !text.is_char_boundary(self.position) {
            self.seek(text, self.position);
        }

        let layout = Layout {
            width: width.max(0.0),
            rows: rows.max(1),
        };
        if self.layout != Some(layout) {
            self.invalidate_layout();
            self.layout = Some(layout);
        }
        layout
    }

    fn connect(&mut self, previous: usize, next: usize) {
        self.links.entry(previous).or_default().next = Some(next);
        self.links.entry(next).or_default().previous = Some(previous);
    }
}

fn visible_start(text: &str, from: usize, limit: usize) -> Option<(usize, usize)> {
    let mut start = from;
    for (offset, character) in text[from..limit].char_indices() {
        match character {
            '\n' | '\r' => start = from + offset + 1,
            character if !character.is_whitespace() => {
                let first_visible = if offset == 0 || from + offset == start {
                    start
                } else {
                    start + grapheme_floor(&text[start..limit], from + offset - start)
                };
                return Some((start, first_visible));
            }
            _ => {}
        }
    }
    None
}

fn grapheme_floor(text: &str, offset: usize) -> usize {
    let mut cursor = GraphemeCursor::new(offset, text.len(), true);
    if cursor.is_boundary(text, 0) == Ok(false) {
        cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0)
    } else {
        offset
    }
}

fn visible_end(text: &str, limit: usize) -> usize {
    let prefix = &text[..limit];
    let offset = prefix.trim_end().len();
    let mut cursor = GraphemeCursor::new(offset, limit, true);
    if cursor.is_boundary(prefix, 0) == Ok(false) {
        cursor
            .next_boundary(prefix, 0)
            .ok()
            .flatten()
            .unwrap_or(limit)
    } else {
        offset
    }
}

fn after_break(text: &str, offset: usize, limit: usize) -> usize {
    let remaining = &text.as_bytes()[offset..limit];
    match remaining {
        [b'\r', b'\n', ..] => offset + 2,
        [b'\r' | b'\n', ..] => offset + 1,
        _ => offset,
    }
}

fn before_break(text: &str, offset: usize) -> usize {
    match &text.as_bytes()[..offset] {
        [.., b'\r', b'\n'] => offset - 2,
        [.., b'\r' | b'\n'] => offset - 1,
        _ => offset,
    }
}

fn hard_break(grapheme: &str) -> bool {
    matches!(grapheme, "\r\n" | "\n" | "\r")
}

fn line_after(
    text: &str,
    start: usize,
    limit: usize,
    layout: Layout,
    hint: &mut usize,
    measure: &mut impl FnMut(&str) -> f32,
) -> Range<usize> {
    let cuts = text[start..limit]
        .grapheme_indices(true)
        .take_while(|(_, grapheme)| !hard_break(grapheme))
        .map(|(offset, grapheme)| start + offset + grapheme.len());
    let end = fit(cuts, start, layout.width, hint, |cut| {
        measure(&text[start..cut])
    });
    start..end
}

fn previous_start(
    text: &str,
    end: usize,
    layout: Layout,
    mut hint: usize,
    measure: &mut impl FnMut(&str) -> f32,
) -> usize {
    let mut start = end;
    for _ in 0..layout.rows {
        if start == 0 {
            break;
        }

        let line_end = before_break(text, start);
        let cuts = text[..line_end]
            .grapheme_indices(true)
            .rev()
            .take_while(|(_, grapheme)| !hard_break(grapheme))
            .map(|(offset, _)| offset);
        start = fit(cuts, line_end, layout.width, &mut hint, |cut| {
            measure(&text[cut..line_end])
        });
    }

    let Some((mut cursor, first_visible)) = visible_start(text, start, end) else {
        return start;
    };

    let mut starts = VecDeque::new();
    while cursor < end {
        let mut line = line_after(text, cursor, end, layout, &mut hint, measure);
        if starts.is_empty() && line.end <= first_visible {
            cursor = first_visible;
            line = line_after(text, cursor, end, layout, &mut hint, measure);
        }

        if starts.len() == layout.rows {
            starts.pop_front();
        }
        starts.push_back(line.start);
        cursor = after_break(text, line.end, end);
    }

    let first = starts.front().copied().unwrap_or(start);
    visible_start(text, first, end).map_or(first, |(start, _)| start)
}

fn fit(
    mut cuts: impl Iterator<Item = usize>,
    anchor: usize,
    width: f32,
    hint: &mut usize,
    mut measure: impl FnMut(usize) -> f32,
) -> usize {
    let mut offsets = vec![anchor];
    let mut low = 0;
    let mut target = (*hint).max(1);
    let mut step = 1;

    loop {
        offsets.extend(cuts.by_ref().take(target + 1 - offsets.len()));
        let mut high = target.min(offsets.len() - 1);
        if high == low {
            break;
        }
        if measure(offsets[high]) > width {
            while high - low > 1 {
                let probe = low + (high - low) / 2;
                if measure(offsets[probe]) > width {
                    high = probe;
                } else {
                    low = probe;
                }
            }
            break;
        }

        low = high;
        if low < target {
            break;
        }
        target += step;
        step *= 2;
    }

    let count = low.max(1).min(offsets.len() - 1);
    if count > 0 {
        *hint = count;
    }
    offsets[count]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn width(text: &str) -> f32 {
        text.graphemes(true).count() as f32
    }

    #[test]
    fn decodes_supported_text_encodings() {
        let expected = "小说\r\n水🙂";
        let mut utf8_bom = vec![0xef, 0xbb, 0xbf];
        utf8_bom.extend_from_slice(expected.as_bytes());
        let mut utf16le = vec![0xff, 0xfe];
        utf16le.extend(expected.encode_utf16().flat_map(u16::to_le_bytes));
        let mut utf16be = vec![0xfe, 0xff];
        utf16be.extend(expected.encode_utf16().flat_map(u16::to_be_bytes));

        for encoded in [expected.as_bytes(), &utf8_bom, &utf16le, &utf16be] {
            assert_eq!(decode(encoded).unwrap(), expected);
        }
        assert_eq!(
            decode(&[0xd0, 0xa1, 0xcb, 0xb5, 0x95, 0x32, 0x82, 0x36]).unwrap(),
            "小说𠀀"
        );
        assert!(decode(&[0xff, 0xfe, 0x41]).is_err());
    }

    #[test]
    fn preserves_graphemes_and_current_position_when_width_changes() {
        let text = "甲👩🏽‍💻乙a\u{301}丙丁";
        let mut pager = Pager::default();
        assert_eq!(pager.page(text, 2.0, 1, width), vec![0.."甲👩🏽‍💻".len()]);
        assert!(pager.next());
        let position = pager.position();
        let lines = pager.page(text, 1.0, 2, width);
        assert_eq!(position, pager.position());
        assert_eq!(&text[lines[0].clone()], "乙");
        assert_eq!(&text[lines[1].clone()], "a\u{301}");

        pager.seek(text, "甲👩".len());
        assert_eq!(pager.position(), "甲".len());
    }

    #[test]
    fn measures_only_the_visible_region_and_reuses_the_page() {
        let text = "甲".repeat(100_000);
        let mut pager = Pager::default();
        let mut calls = 0;
        let lines = pager.page(&text, 20.0, 10, |line| {
            assert!(line.len() <= 100);
            calls += 1;
            width(line)
        });
        assert_eq!(lines.len(), 10);
        assert!(calls <= 25);
        assert_eq!(lines, pager.page(&text, 20.0, 10, |_| panic!()));
    }

    #[test]
    fn skips_blank_pages_and_preserves_inner_blank_lines() {
        let text = " \r\n甲\r\n\r\n乙\r\n　\r\n";
        let mut pager = Pager::default();
        let lines = pager.page(text, 10.0, 3, width);
        assert_eq!(
            lines
                .iter()
                .map(|line| &text[line.clone()])
                .collect::<Vec<_>>(),
            ["甲", "", "乙"]
        );
        assert!(!pager.next());
        assert!(Pager::default().page("\n　\r", 5.0, 2, width).is_empty());
    }

    #[test]
    fn skips_indentation_without_splitting_a_grapheme() {
        let text = "  \u{301}全";
        let mut pager = Pager::default();
        let lines = pager.page(text, 1.0, 2, width);
        assert_eq!(&text[lines[0].clone()], " \u{301}");
        assert_eq!(&text[lines[1].clone()], "全");
    }

    #[test]
    fn navigation_round_trips_over_blank_lines() {
        let text = "甲\r\n\r\n\r\n乙丙\n丁";
        let mut pager = Pager::default();
        pager.page(text, 2.0, 1, width);
        assert!(pager.next());
        let position = pager.position();
        let expected = pager.page(text, 2.0, 1, width);
        assert!(pager.previous(text, 2.0, 1, width));
        assert_eq!(pager.position(), 0);
        pager.page(text, 2.0, 1, width);
        assert!(pager.next());
        assert_eq!(pager.position(), position);
        assert_eq!(pager.page(text, 2.0, 1, width), expected);
    }

    #[test]
    fn previous_after_seek_works_without_laying_out_the_prefix() {
        let text = "0123456789".repeat(40_000);
        let mut pager = Pager::default();
        let position = 200_001;
        pager.seek(&text, position);
        assert!(pager.previous(&text, 4.0, 2, |line| {
            assert!(line.len() <= 24);
            width(line)
        }));
        assert_eq!(pager.position(), position - 8);
        assert_eq!(
            pager.page(&text, 4.0, 2, width),
            [position - 8..position - 4, position - 4..position]
        );
        assert!(pager.next());
        assert_eq!(pager.position(), position);
    }
}
