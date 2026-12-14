pub struct Chapter {
    pub title: String,
    pub offset: usize,
}

pub fn scan(text: &str) -> Vec<Chapter> {
    let mut chapters = Vec::new();
    let mut offset = 0;
    let mut has_preface = false;

    for line in text.split_inclusive(['\r', '\n']) {
        let title = line
            .trim_start_matches(|character: char| {
                character.is_whitespace() || character == '\u{feff}'
            })
            .trim_end();
        if is_heading(title) {
            if has_preface && chapters.is_empty() {
                chapters.push(Chapter {
                    title: "开头".to_owned(),
                    offset: 0,
                });
            }
            chapters.push(Chapter {
                title: title.to_owned(),
                offset,
            });
        } else if !title.is_empty() {
            has_preface = true;
        }
        offset += line.len();
    }

    chapters
}

fn is_heading(title: &str) -> bool {
    if title.chars().nth(80).is_some() || title.contains('。') {
        return false;
    }

    if let Some(numbered) = title.strip_prefix('第') {
        let numbered = numbered.trim_start();
        let unit = numbered.trim_start_matches(chinese_number);
        if unit.len() == numbered.len() {
            return false;
        }

        let mut rest = unit.trim_start().chars();
        let Some(unit @ ('章' | '卷' | '节' | '回' | '節')) = rest.next() else {
            return false;
        };
        let suffix = rest.as_str();
        if separated(suffix) {
            return true;
        }
        if suffix.starts_with(['，', ',', '；', ';', '的', '是', '里', '中']) {
            return false;
        }
        return match unit {
            '节' | '節' => !suffix.starts_with(['课', '課']),
            '回' => !suffix.starts_with(['合', '来', '來', '去']),
            _ => true,
        };
    }

    if title
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("chapter"))
    {
        let rest = &title[7..];
        let number = rest.trim_start();
        let suffix = number.trim_start_matches(decimal_digit);
        return rest.len() != number.len() && suffix.len() != number.len() && separated(suffix);
    }

    ["序", "序言", "序章", "前言", "楔子", "后记", "後記", "尾声"]
        .into_iter()
        .any(|heading| title.strip_prefix(heading).is_some_and(separated))
}

fn decimal_digit(character: char) -> bool {
    matches!(character, '0'..='9' | '０'..='９')
}

fn chinese_number(character: char) -> bool {
    decimal_digit(character)
        || "零〇○一二三四五六七八九十百千万亿两兩萬億壹贰貳叁參肆伍陆陸柒捌玖拾佰仟廿卅卌"
            .contains(character)
}

fn separated(suffix: &str) -> bool {
    suffix.is_empty()
        || suffix.starts_with(|character: char| {
            character.is_whitespace() || "：:·.-－—–、".contains(character)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_headings_and_preserves_original_byte_offsets() {
        let text =
            "书名\r\n\r\n　第一卷 起点\r\n第 ２ 章：火光\n第三節水声\r第十二回 梦\nChapter 2: Wind";
        let chapters = scan(text);
        let expected = [
            ("开头", "书名"),
            ("第一卷 起点", "　第一卷"),
            ("第 ２ 章：火光", "第 ２ 章"),
            ("第三節水声", "第三節"),
            ("第十二回 梦", "第十二回"),
            ("Chapter 2: Wind", "Chapter 2"),
        ];

        assert_eq!(chapters.len(), expected.len());
        for (chapter, (title, start)) in chapters.iter().zip(expected) {
            assert_eq!(chapter.title, title);
            assert_eq!(Some(chapter.offset), text.find(start));
        }
    }

    #[test]
    fn detects_special_headings_without_adding_an_opening_for_blank_lines() {
        let chapters = scan("\u{feff}\r\n　 \n序\n楔子：旧事\n后记 作者的话\nCHAPTER １０");
        let titles: Vec<_> = chapters
            .iter()
            .map(|chapter| chapter.title.as_str())
            .collect();
        assert_eq!(
            titles,
            ["序", "楔子：旧事", "后记 作者的话", "CHAPTER １０"]
        );
    }

    #[test]
    fn skips_body_lines_and_returns_empty_without_headings() {
        assert!(
            scan(
                "他看完了第一章。\n第一章是起点\n第一章，事情还没结束\n第三节课后回家\n第一回合结束\n后记得回信\nChapter2\nChapter 2nd Edition\n"
            )
            .is_empty()
        );
        assert!(scan("普通正文\n").is_empty());
        assert!(scan("\r\n　").is_empty());
    }
}
