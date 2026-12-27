use crate::repositories::core::LocalRepository;
use crate::services::contracts::{
    ChapterDeleteRequest, ChapterDto, ChapterListRequest, ChapterMoveRequest,
    ChapterUpsertRequest, IdRequest, ImportChapterRow, TextbookDto,
    TextbookImportApplyRequest, TextbookImportPreviewDto, TextbookImportPreviewRequest,
    TextbookListRequest, TextbookUpsertRequest,
};
use crate::services::error::{CoreError, Result};
use std::io::Read;
use std::sync::Arc;

/// 教材 / 章节目录维护与目录导入。SQL 全在仓库层；本层负责校验与文本解析。
pub struct LibraryService {
    repository: Arc<LocalRepository>,
}

impl LibraryService {
    pub fn new(repository: Arc<LocalRepository>) -> Self {
        Self { repository }
    }

    pub fn textbooks(&self, request: TextbookListRequest) -> Result<Vec<TextbookDto>> {
        self.repository.list_textbooks(request.subject_id.as_deref())
    }

    pub fn textbook_upsert(&self, request: TextbookUpsertRequest) -> Result<TextbookDto> {
        if request.name.trim().is_empty() {
            return Err(CoreError::validation("教材名称不能为空"));
        }
        self.repository.upsert_textbook(&request)
    }

    pub fn textbook_delete(&self, request: IdRequest) -> Result<()> {
        self.repository.delete_textbook(&request)
    }

    pub fn chapters(&self, request: ChapterListRequest) -> Result<Vec<ChapterDto>> {
        self.repository.list_chapters(&request.textbook_id)
    }

    pub fn chapter_upsert(&self, request: ChapterUpsertRequest) -> Result<ChapterDto> {
        if request.title.trim().is_empty() {
            return Err(CoreError::validation("章节标题不能为空"));
        }
        self.repository.upsert_chapter(&request)
    }

    pub fn chapter_delete(&self, request: ChapterDeleteRequest) -> Result<()> {
        self.repository.delete_chapter(&request.textbook_id, &request.id)
    }

    pub fn chapter_move(&self, request: ChapterMoveRequest) -> Result<ChapterDto> {
        if request.direction != "up" && request.direction != "down" {
            return Err(CoreError::validation("移动方向只允许 up/down"));
        }
        self.repository.move_chapter(&request)
    }

    /// 目录导入预览：粘贴文本、或从本地文件（txt/csv/md/docx/xlsx）提取文本后统一解析。
    /// 只解析不落库，教师在界面确认后才调用 import_apply。
    pub fn import_preview(
        &self,
        request: TextbookImportPreviewRequest,
    ) -> Result<TextbookImportPreviewDto> {
        let mut warnings: Vec<String> = Vec::new();
        let text = if let Some(path) = &request.file_path {
            extract_text_from_file(path, &mut warnings)?
        } else {
            request
                .raw_text
                .clone()
                .ok_or_else(|| CoreError::validation("请粘贴目录文本或选择目录文件"))?
        };
        let (rows, mut parse_warnings) = parse_directory_text(&text);
        warnings.append(&mut parse_warnings);
        if rows.is_empty() {
            return Err(CoreError::validation(
                "没有从文本中解析出任何章节，请检查目录格式后重试",
            ));
        }
        if rows.len() > 500 {
            return Err(CoreError::validation("单次导入章节数不能超过 500"));
        }
        Ok(TextbookImportPreviewDto { rows, warnings })
    }

    pub fn import_apply(
        &self,
        request: TextbookImportApplyRequest,
    ) -> Result<Vec<ChapterDto>> {
        if request.rows.is_empty() {
            return Err(CoreError::validation("导入内容为空"));
        }
        if request.rows.len() > 500 {
            return Err(CoreError::validation("单次导入章节数不能超过 500"));
        }
        for row in &request.rows {
            if row.title.trim().is_empty() {
                return Err(CoreError::validation("导入章节标题不能为空"));
            }
            if !(0..=4).contains(&row.depth) {
                return Err(CoreError::validation("章节层级必须在 0 到 4 之间"));
            }
        }
        self.repository
            .import_chapters(&request.textbook_id, &request.rows)?;
        self.repository.list_chapters(&request.textbook_id)
    }
}

/// 解析目录文本为 (标题, 层级) 行。识别规则（按优先级）：
/// 1. CSV/TSV：首列形如 1 / 1.2 / 1.2.3 的编号决定层级，次列为标题；
///    或首列为纯层级数字。
/// 2. 行首编号 1. / 1.1 / 一、 / （一）：点分编号按点数定层级。
/// 3. 关键词：第X章/单元/模块 → 0 级；第X节/课题 → 1 级；第X课时 → 2 级。
/// 4. 行首缩进（空格/制表符）每 2 空格或 1 制表符加一级。
/// 5. 其余行继承上一行层级。
pub fn parse_directory_text(text: &str) -> (Vec<ImportChapterRow>, Vec<String>) {
    let mut rows: Vec<ImportChapterRow> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut last_depth: i64 = 0;
    for (index, raw_line) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw_line.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        // CSV / TSV
        let separator = if line.contains('\t') {
            Some('\t')
        } else if line.matches(',').count() == 1 && !line.contains('，') {
            Some(',')
        } else {
            None
        };
        if let Some(sep) = separator {
            let mut parts = line.splitn(2, sep);
            let first = parts.next().unwrap_or("").trim();
            let second = parts.next().unwrap_or("").trim();
            if !second.is_empty() {
                if let Some(depth) = dotted_depth(first) {
                    rows.push(ImportChapterRow {
                        title: second.to_string(),
                        depth,
                    });
                    last_depth = depth;
                    continue;
                }
                if let Ok(level) = first.parse::<i64>() {
                    if (0..=4).contains(&level) {
                        rows.push(ImportChapterRow {
                            title: second.to_string(),
                            depth: level,
                        });
                        last_depth = level;
                        continue;
                    }
                }
            }
        }
        let indent_depth = indent_level(line);
        let content = line.trim();
        let (title, mut depth) = classify_line(content);
        if indent_depth > 0 && dotted_depth(title_prefix_number(content)).is_none() {
            depth = depth.max(indent_depth);
        }
        if title.is_empty() {
            warnings.push(format!("第 {line_no} 行无法解析，已跳过"));
            continue;
        }
        if depth > last_depth + 1 && !rows.is_empty() {
            depth = last_depth + 1;
        }
        rows.push(ImportChapterRow { title, depth });
        last_depth = depth;
    }
    (rows, warnings)
}

fn title_prefix_number(content: &str) -> &str {
    content.split([' ', '、']).next().unwrap_or("")
}

/// "1" → 0，"1.2" → 1，"1.2.3" → 2；非点分编号返回 None。
fn dotted_depth(value: &str) -> Option<i64> {
    let value = value.trim().trim_end_matches(['.', '、']);
    if value.is_empty() || !value.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let parts: Vec<&str> = value.split('.').filter(|part| !part.is_empty()).collect();
    if parts.is_empty() || parts.iter().any(|part| part.parse::<i64>().is_err()) {
        return None;
    }
    Some((parts.len() as i64 - 1).min(4))
}

fn indent_level(line: &str) -> i64 {
    let mut spaces = 0i64;
    for ch in line.chars() {
        match ch {
            '\t' => spaces += 2,
            ' ' | '\u{3000}' => spaces += 1,
            _ => break,
        }
    }
    (spaces / 2).min(4)
}

fn classify_line(content: &str) -> (String, i64) {
    // 点分编号开头：1.2 标题 / 1.2.3、标题
    let first_token = content
        .split([' ', '\t', '、'])
        .next()
        .unwrap_or("")
        .trim_end_matches('.');
    if let Some(depth) = dotted_depth(first_token) {
        let title = content[first_token.len()..].trim_start_matches(['.', '、', ' ', '\t']);
        if !title.is_empty() {
            return (title.trim().to_string(), depth);
        }
    }
    // 关键词层级
    let depth = if starts_with_unit_keyword(content) {
        0
    } else if content.contains("节") && content.starts_with('第') || content.starts_with("课题") {
        1
    } else if content.starts_with("第") && content.contains("课时") {
        2
    } else {
        0
    };
    (content.to_string(), depth)
}

fn starts_with_unit_keyword(content: &str) -> bool {
    if !content.starts_with('第') {
        return false;
    }
    ["章", "单元", "模块", "部分"]
        .iter()
        .any(|keyword| content[3.min(content.len())..].contains(keyword))
        && content.len() < 40
}

/// 从本地文件提取纯文本：txt/csv/md 直接读；docx 读 word/document.xml；
/// xlsx 读共享字符串与第一个工作表。文件由教师在本机选择，路径不出本机。
fn extract_text_from_file(path: &str, warnings: &mut Vec<String>) -> Result<String> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".txt") || lower.ends_with(".csv") || lower.ends_with(".md") {
        let bytes = std::fs::read(path)
            .map_err(|e| CoreError::io(format!("读取文件失败：{e}")))?;
        return Ok(String::from_utf8_lossy(&bytes).into_owned());
    }
    if lower.ends_with(".docx") {
        let xml = read_zip_entry(path, "word/document.xml")?;
        return Ok(docx_xml_to_text(&xml));
    }
    if lower.ends_with(".xlsx") {
        let shared = read_zip_entry(path, "xl/sharedStrings.xml").unwrap_or_default();
        let strings = extract_xml_texts(&shared, "t");
        if !strings.is_empty() {
            return Ok(strings.join("\n"));
        }
        warnings.push("未能从 xlsx 读取共享字符串，尝试读取第一个工作表".to_string());
        let sheet = read_zip_entry(path, "xl/worksheets/sheet1.xml")?;
        let values = extract_xml_texts(&sheet, "v");
        return Ok(values.join("\n"));
    }
    Err(CoreError::validation(
        "只支持 .txt / .csv / .md / .docx / .xlsx 文件导入目录",
    ))
}

fn read_zip_entry(path: &str, entry: &str) -> Result<String> {
    let file = std::fs::File::open(path)
        .map_err(|e| CoreError::io(format!("打开文件失败：{e}")))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| CoreError::validation(format!("文件不是有效的 Office 文档：{e}")))?;
    let mut target = archive
        .by_name(entry)
        .map_err(|_| CoreError::validation(format!("文档中缺少 {entry}，无法提取目录")))?;
    let mut content = String::new();
    target
        .read_to_string(&mut content)
        .map_err(|e| CoreError::io(format!("读取文档内容失败：{e}")))?;
    Ok(content)
}

fn docx_xml_to_text(xml: &str) -> String {
    let with_breaks = xml
        .replace("</w:p>", "\n")
        .replace("<w:tab/>", "\t")
        .replace("<w:br/>", "\n");
    strip_tags(&with_breaks)
}

fn extract_xml_texts(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let alt_open = format!("<{tag} ");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = xml;
    loop {
        let start = match (rest.find(&open), rest.find(&alt_open)) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let after = &rest[start..];
        let Some(gt) = after.find('>') else { break };
        let body = &after[gt + 1..];
        let Some(end) = body.find(&close) else { break };
        let text = strip_tags(&body[..end]);
        let text = text.trim().to_string();
        if !text.is_empty() {
            out.push(text);
        }
        rest = &body[end + close.len()..];
    }
    out
}

fn strip_tags(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut in_tag = false;
    for ch in xml.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    unescape_xml(&out)
}

fn unescape_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}
