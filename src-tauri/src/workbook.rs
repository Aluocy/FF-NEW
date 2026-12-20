use crate::{Result, err};
use calamine::{Data, Reader, Xlsx, open_workbook};
use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{Cursor, Read, Write},
    path::Path,
};
use unicode_normalization::UnicodeNormalization;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Clone, Default, Serialize)]
pub struct Contacts {
    pub emails: Vec<String>,
    pub phones: Vec<String>,
}
pub type ContactsByCompany = HashMap<String, Contacts>;

pub struct Row {
    pub num: usize,
    pub name: String,
    pub flags: u8,
    pub member: String,
    pub website: String,
    pub body: String,
    pub subject: String,
    pub draft_round: Option<i64>,
}
pub struct Book {
    pub rows: Vec<Row>,
    pub header: usize,
    pub body_col: usize,
    pub subject_col: usize,
    pub round_col: usize,
}
pub fn normalize(s: &str) -> String {
    s.nfkc()
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn sources(f: u8) -> &'static str {
    match f {
        1 => "JC",
        2 => "WCA",
        _ => "JC,WCA",
    }
}
fn cell(c: Option<&Data>) -> String {
    match c {
        None | Some(Data::Empty) => String::new(),
        Some(v) => v.to_string().trim().to_owned(),
    }
}
pub fn sheets(path: &Path) -> Result<Vec<String>> {
    check_size(path)?;
    let w: Xlsx<_> = open_workbook(path).map_err(err)?;
    Ok(w.sheet_names())
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Columns {
    pub company: usize,
    pub source: usize,
    pub member: Option<usize>,
    pub website: Option<usize>,
    pub header_row: Option<usize>,
}
impl Default for Columns {
    fn default() -> Self {
        Self {
            company: 2,
            source: 14,
            member: Some(3),
            website: Some(12),
            header_row: None,
        }
    }
}
impl Columns {
    fn number_list(self) -> [Option<usize>; 4] {
        [
            Some(self.company),
            Some(self.source),
            self.member,
            self.website,
        ]
    }
    fn validate(self, end_col: usize) -> Result<()> {
        let mut fields = self.number_list().into_iter().flatten().collect::<Vec<_>>();
        if fields.iter().any(|&c| c == 0 || c > end_col + 1) {
            return Err("所选列超出工作表范围，请检查列设置。".into());
        }
        fields.sort_unstable();
        if fields.windows(2).any(|w| w[0] == w[1]) {
            return Err("公司名称、来源和辅助资料必须使用不同的列。".into());
        }
        Ok(())
    }
}
fn range(path: &Path, sheet: &str) -> Result<calamine::Range<Data>> {
    let mut w: Xlsx<_> = open_workbook(path).map_err(err)?;
    w.worksheet_range(sheet).map_err(err)
}
fn at(range: &calamine::Range<Data>, r: usize, c: usize) -> String {
    cell(range.get_value((r as u32, c as u32)))
}
fn header(range: &calamine::Range<Data>, mapping: Columns) -> Result<usize> {
    let start = range.start().ok_or("工作表为空")?.0 as usize;
    let end = range.end().ok_or("工作表为空")?;
    mapping.validate(end.1 as usize)?;
    if let Some(row) = mapping.header_row {
        if row <= start
            || row > end.0 as usize
            || at(range, row - 1, mapping.company - 1).is_empty()
            || at(range, row - 1, mapping.source - 1).is_empty()
        {
            return Err("表头行无效，或该行缺少公司名称列和来源列的表头。".into());
        }
        return Ok(row - 1);
    }
    (start..=(start + 25).min(end.0 as usize))
        .find(|&r| {
            let company = at(range, r, mapping.company - 1);
            let source = at(range, r, mapping.source - 1);
            ["公司名称", "公司名", "客户名称", "company name", "company"]
                .contains(&company.to_lowercase().as_str())
                && ["源头文件", "来源文件", "来源", "会员来源", "source"]
                    .contains(&source.to_lowercase().as_str())
        })
        .ok_or_else(|| "未能识别所选列的表头，请指定实际的 Excel 表头行。".into())
}
/// Read contacts from the original snapshot for old and new jobs alike. The
/// draft model only receives the verified company profile, never these values.
pub fn lookup_contacts(path: &Path, sheet: &str, mapping: Columns) -> Result<ContactsByCompany> {
    let data = range(path, sheet)?;
    let hdr = header(&data, mapping)?;
    let (last_row, last_col) = data.end().ok_or("工作表为空")?;
    let columns: Vec<_> = (0..=last_col as usize)
        .filter_map(|c| {
            if mapping.number_list().contains(&Some(c + 1)) {
                return None;
            }
            let key = normalize(&at(&data, hdr, c)).replace([' ', '-', '_', '.', ':', '：'], "");
            let key = key.trim_end_matches(|ch: char| ch.is_ascii_digit());
            if [
                "邮箱",
                "电子邮箱",
                "电子邮件",
                "邮件地址",
                "公司邮箱",
                "联系邮箱",
                "email",
                "emails",
                "emailaddress",
                "contactemail",
                "companyemail",
                "mail",
            ]
            .contains(&key)
            {
                Some((c, true))
            } else if [
                "电话",
                "联系电话",
                "联系方式",
                "联系电话号码",
                "公司电话",
                "座机",
                "手机",
                "手机号",
                "手机号码",
                "whatsapp",
                "whatsappnumber",
                "mobile",
                "mobilenumber",
                "mobilephone",
                "phone",
                "phonenumber",
                "tel",
                "telephone",
                "telephonenumber",
                "contactphone",
            ]
            .contains(&key)
            {
                Some((c, false))
            } else {
                None
            }
        })
        .collect();
    let mut contacts = ContactsByCompany::new();
    if columns.is_empty() {
        return Ok(contacts);
    }
    for r in hdr + 1..=last_row as usize {
        let name = normalize(&at(&data, r, mapping.company - 1));
        if name.is_empty() {
            continue;
        }
        for &(col, email) in &columns {
            let value: String = at(&data, r, col).chars().take(320).collect();
            if !(if email {
                value.contains('@')
            } else {
                value.chars().filter(|c| c.is_ascii_digit()).count() >= 7
            }) {
                continue;
            }
            let record = contacts.entry(name.clone()).or_default();
            let list = if email {
                &mut record.emails
            } else {
                &mut record.phones
            };
            if list.len() < 48 && !list.contains(&value) {
                list.push(value);
            }
        }
    }
    Ok(contacts)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetPreview {
    columns: Vec<ColumnPreview>,
    header_row: usize,
    rows: Vec<RowPreview>,
    warning: String,
    draft_rows: usize,
    unversioned_draft_rows: usize,
    draft_rounds: Vec<i64>,
    filename_round: Option<i64>,
}
#[derive(Serialize)]
struct ColumnPreview {
    number: usize,
    label: String,
    title: String,
}
#[derive(Serialize)]
struct RowPreview {
    number: usize,
    company: String,
    source: String,
    member: String,
    website: String,
}
pub const MAX_FILE_SIZE: u64 = 45_000_000;
pub fn check_size(path: &Path) -> Result<()> {
    if std::fs::metadata(path).map_err(err)?.len() > MAX_FILE_SIZE {
        return Err("Excel 文件超过 45 MB".into());
    }
    Ok(())
}
const DRAFT_HEADERS: [&str; 3] = ["开发信内容", "开发信标题", "开发信版本"];
pub const MAX_DRAFT_ROUND: i64 = 999_999;

fn round_number(value: &str) -> Option<i64> {
    let value = value.trim();
    let digits = value.strip_prefix(['V', 'v']).unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits
        .parse()
        .ok()
        .filter(|n| (1..=MAX_DRAFT_ROUND).contains(n))
}

pub fn filename_round(path: &Path) -> Option<i64> {
    let (_, suffix) = path.file_stem()?.to_str()?.rsplit_once("-开发信-")?;
    let label = suffix.split('-').next()?;
    label
        .starts_with(['V', 'v'])
        .then(|| round_number(label))
        .flatten()
}

fn draft_columns(
    range: &calamine::Range<Data>,
    header: usize,
    last_column: usize,
    mapping: Columns,
) -> Result<[Option<usize>; 3]> {
    let mut columns = [None; 3];
    for column in 0..=last_column {
        let title = at(range, header, column);
        let Some(index) = DRAFT_HEADERS.iter().position(|&label| label == title) else {
            continue;
        };
        if columns[index].replace(column).is_some() {
            return Err("开发信表头重复".into());
        }
        if mapping.number_list().contains(&Some(column + 1)) {
            return Err("开发信列不能用作查询来源或公司资料。".into());
        }
    }
    Ok(columns)
}

pub fn preview(path: &Path, sheet: &str, mapping: Columns) -> Result<SheetPreview> {
    check_size(path)?;
    let range = range(path, sheet)?;
    let first = range.start().ok_or("工作表为空")?.0 as usize;
    let (last_row, last_col) = range.end().ok_or("工作表为空")?;
    let (h, mut warning) = match header(&range, mapping) {
        Ok(h) => (h, String::new()),
        Err(warning) => (
            mapping
                .header_row
                .and_then(|r| r.checked_sub(1))
                .filter(|r| (first..=last_row as usize).contains(r))
                .unwrap_or(first),
            warning,
        ),
    };
    let clip = |s: String| -> String { s.chars().take(120).collect() };
    let columns = (0..=last_col as usize)
        .map(|c| ColumnPreview {
            number: c + 1,
            label: col(c + 1),
            title: clip(at(&range, h, c)),
        })
        .collect();
    let get = |r: usize, c: usize| -> String {
        c.checked_sub(1)
            .filter(|c| *c <= last_col as usize)
            .map(|c| clip(at(&range, r, c)))
            .unwrap_or_default()
    };
    let rows: Vec<_> = (h + 1..=last_row as usize)
        .filter_map(|r| {
            let company = get(r, mapping.company);
            if company.is_empty() {
                return None;
            }
            Some(RowPreview {
                number: r + 1,
                company,
                source: get(r, mapping.source),
                member: get(r, mapping.member.unwrap_or(0)),
                website: get(r, mapping.website.unwrap_or(0)),
            })
        })
        .take(4)
        .collect();
    if rows.is_empty() && warning.is_empty() {
        warning = "表头之后没有可处理的公司。".into();
    }
    let mut draft_rows = 0;
    let mut unversioned_draft_rows = 0;
    let mut draft_rounds = std::collections::BTreeSet::new();
    if warning.is_empty() {
        match draft_columns(&range, h, last_col as usize, mapping) {
            Ok([Some(body), Some(subject), version]) => {
                for row in h + 1..=last_row as usize {
                    if at(&range, row, mapping.company - 1).is_empty()
                        || at(&range, row, body).is_empty()
                        || at(&range, row, subject).is_empty()
                    {
                        continue;
                    }
                    draft_rows += 1;
                    let raw = version
                        .map(|column| at(&range, row, column))
                        .unwrap_or_default();
                    if let Some(number) = round_number(&raw) {
                        draft_rounds.insert(number);
                    } else if raw.is_empty() {
                        unversioned_draft_rows += 1;
                    } else {
                        warning = format!(
                            "Excel 第 {} 行的开发信版本无效，请填写 V1、V2 等轮次。",
                            row + 1
                        );
                        break;
                    }
                }
            }
            Ok(_) => {}
            Err(error) => warning = error,
        }
    }
    Ok(SheetPreview {
        draft_rows,
        unversioned_draft_rows,
        draft_rounds: draft_rounds.into_iter().collect(),
        filename_round: filename_round(path),
        columns,
        header_row: h + 1,
        rows,
        warning,
    })
}
pub fn read(path: &Path, sheet: &str, mapping: Columns) -> Result<Book> {
    let range = range(path, sheet)?;
    let end = range.end().ok_or("工作表为空")?;
    let hdr = header(&range, mapping)?;
    let get = |r: usize, c: usize| at(&range, r, c);
    let [existing_body, existing_subject, existing_round] =
        draft_columns(&range, hdr, end.1 as usize, mapping)?;
    let mut next = end.1 as usize + 1;
    let mut output_column = |existing: Option<usize>| -> usize {
        existing.unwrap_or_else(|| {
            let column = next;
            next += 1;
            column
        })
    };
    let body_col = output_column(existing_body);
    let subject_col = output_column(existing_subject);
    let round_col = output_column(existing_round);
    let mut rows = Vec::new();
    for r in hdr + 1..=end.0 as usize {
        let name = get(r, mapping.company - 1);
        if name.is_empty() {
            continue;
        }
        let n = get(r, mapping.source - 1).to_uppercase();
        let body = existing_body.map(|c| get(r, c)).unwrap_or_default();
        let subject = existing_subject.map(|c| get(r, c)).unwrap_or_default();
        let raw = existing_round.map(|c| get(r, c)).unwrap_or_default();
        let draft_round = round_number(&raw);
        if !body.is_empty() && !subject.is_empty() && !raw.is_empty() && draft_round.is_none() {
            return Err(format!("Excel 第 {} 行的开发信版本无效。", r + 1));
        }
        rows.push(Row {
            num: r + 1,
            name,
            flags: u8::from(n.contains("JC")) + 2 * u8::from(n.contains("WCA")),
            member: mapping.member.map(|c| get(r, c - 1)).unwrap_or_default(),
            website: mapping.website.map(|c| get(r, c - 1)).unwrap_or_default(),
            body,
            subject,
            draft_round,
        });
    }
    if rows.is_empty() {
        return Err("没有可处理的公司".into());
    }
    Ok(Book {
        rows,
        header: hdr + 1,
        body_col,
        subject_col,
        round_col,
    })
}

fn entry<R: Read + std::io::Seek>(z: &mut ZipArchive<R>, p: &str) -> Result<String> {
    let mut f = z.by_name(p).map_err(err)?;
    if f.size() > 150_000_000 {
        return Err("Excel 内部 XML 过大".into());
    }
    let mut s = String::new();
    f.read_to_string(&mut s).map_err(err)?;
    Ok(s)
}
pub fn doc_text(b: &[u8]) -> Result<String> {
    let mut z = ZipArchive::new(Cursor::new(b)).map_err(err)?;
    let xml = entry(&mut z, "word/document.xml")?;
    let d = Document::parse(&xml).map_err(err)?;
    Ok(d.descendants()
        .filter(|n| n.has_tag_name("p"))
        .map(|p| {
            p.descendants()
                .filter(|n| n.has_tag_name("t"))
                .filter_map(|n| n.text())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n"))
}
pub fn template(p: &Path) -> Result<String> {
    if std::fs::metadata(p).map_err(err)?.len() > 15_000_000 {
        return Err("Word 模板超过 15 MB".into());
    }
    doc_text(&std::fs::read(p).map_err(err)?)
}
fn rel_path(base: &str, target: &str) -> Result<String> {
    let mut parts = if target.starts_with('/') {
        vec![]
    } else {
        base.split('/').collect()
    };
    for part in target.trim_start_matches('/').split('/') {
        match part {
            "" | "." => (),
            ".." => {
                parts.pop().ok_or("工作簿关系路径无效")?;
            }
            x => parts.push(x),
        }
    }
    Ok(parts.join("/"))
}
fn relationships(xml: &str, base: &str) -> Result<HashMap<String, String>> {
    let d = Document::parse(xml).map_err(err)?;
    d.descendants()
        .filter(|n| n.has_tag_name("Relationship") && n.attribute("TargetMode") != Some("External"))
        .map(|n| {
            Ok((
                n.attribute("Id").ok_or("缺少关系 ID")?.into(),
                rel_path(base, n.attribute("Target").ok_or("缺少关系目标")?)?,
            ))
        })
        .collect()
}
fn col(mut c: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (c % 26) as u8) as char);
        if c < 26 {
            return s;
        }
        c = c / 26 - 1;
    }
}
fn col_index(s: &str) -> usize {
    s.bytes()
        .take_while(u8::is_ascii_alphabetic)
        .fold(0, |n, c| {
            n * 26 + usize::from(c.to_ascii_uppercase() - b'A' + 1)
        })
        .saturating_sub(1)
}
fn xml_text(v: &str) -> String {
    v.chars()
        .filter(|&c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "&#13;")
}
fn tagged(raw: &str, n: Node<'_, '_>, local: &str) -> String {
    let s = &raw[n.range().start + 1..n.range().end];
    let q = s
        .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .next()
        .unwrap_or("");
    q.rsplit_once(':')
        .map_or_else(|| local.to_string(), |(p, _)| format!("{p}:{local}"))
}
fn text_cell(raw: &str, row: Node<'_, '_>, r: usize, c: usize, v: &str) -> String {
    let a = col(c);
    let cn = tagged(raw, row, "c");
    let i = tagged(raw, row, "is");
    let t = tagged(raw, row, "t");
    format!(
        "<{cn} r=\"{a}{r}\" t=\"inlineStr\"><{i}><{t} xml:space=\"preserve\">{}</{t}></{i}></{cn}>",
        xml_text(v)
    )
}
type Edit = (std::ops::Range<usize>, String);
fn changes(raw: &str, mut edits: Vec<Edit>) -> Result<String> {
    edits.sort_by_key(|e| (e.0.start, e.0.end));
    let mut out = String::with_capacity(raw.len());
    let mut cursor = 0;
    for (r, v) in edits {
        if r.start < cursor {
            return Err("工作簿 XML 更新范围重叠".into());
        }
        out.push_str(&raw[cursor..r.start]);
        out.push_str(&v);
        cursor = r.end;
    }
    out.push_str(&raw[cursor..]);
    Ok(out)
}
fn closing(raw: &str, n: Node<'_, '_>) -> Result<usize> {
    let r = n.range();
    raw[r.clone()]
        .rfind("</")
        .map(|at| r.start + at)
        .ok_or_else(|| "工作簿 XML 缺少关闭标签".into())
}
fn set_attr(n: Node<'_, '_>, name: &str, val: String, edits: &mut Vec<Edit>) {
    if let Some(a) = n.attributes().find(|a| a.name() == name) {
        edits.push((a.range_value(), val));
    }
}
fn extend_ref(v: &str, last: usize) -> String {
    let (a, b) = v.split_once(':').unwrap_or((v, v));
    let row = b.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    format!("{a}:{}{row}", col(last.max(col_index(b))))
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ExportMode {
    #[default]
    All,
    Success,
    Failure,
}

struct RowSelection {
    header: usize,
    last: usize,
    kept: Vec<usize>,
    compact: bool,
}
impl RowSelection {
    fn includes(&self, row: usize) -> bool {
        row <= self.header || row > self.last || self.kept.binary_search(&row).is_ok()
    }
    fn through(&self, row: usize) -> usize {
        if row <= self.header {
            return row;
        }
        self.header + self.kept.partition_point(|&old| old <= row) + row.saturating_sub(self.last)
    }
    fn position(&self, row: usize) -> usize {
        if self.compact { self.through(row) } else { row }
    }
    fn reference(&self, reference: &str) -> Option<String> {
        fn cell(s: &str) -> Option<(&str, usize)> {
            let (column, row) = s.split_at(s.bytes().take_while(u8::is_ascii_alphabetic).count());
            Some((column, row.parse().ok()?))
        }
        let parsed = if let Some((first, last)) = reference.split_once(':') {
            cell(first).zip(cell(last))
        } else {
            cell(reference).map(|c| (c, c))
        };
        let Some(((left, first), (right, last))) = parsed else {
            return Some(reference.to_owned());
        };
        let before = self.through(first.saturating_sub(1));
        let end = self.through(last);
        if before >= end {
            return None;
        }
        if !self.compact {
            return Some(reference.to_owned());
        }
        let start = before + 1;
        Some(if start == end && left == right {
            format!("{left}{start}")
        } else {
            format!("{left}{start}:{right}{end}")
        })
    }
}

pub fn export(
    source: &Path,
    target: &Path,
    sheet: &str,
    book: &Book,
    letters: &BTreeMap<usize, (String, String, Option<i64>)>,
    mode: ExportMode,
) -> Result<()> {
    let mut z = ZipArchive::new(File::open(source).map_err(err)?).map_err(err)?;
    let wx = entry(&mut z, "xl/workbook.xml")?;
    let wd = Document::parse(&wx).map_err(err)?;
    let rid = |n: Node<'_, '_>| {
        n.attributes()
            .find(|a| a.name() == "id" && a.namespace().is_some())
            .map(|a| a.value().to_owned())
    };
    let id = wd
        .descendants()
        .find(|n| n.has_tag_name("sheet") && n.attribute("name") == Some(sheet))
        .and_then(rid)
        .ok_or("工作表关系不存在")?;
    let sheet_path = relationships(&entry(&mut z, "xl/_rels/workbook.xml.rels")?, "xl")?
        .remove(&id)
        .ok_or("工作表路径不存在")?;
    let raw = entry(&mut z, &sheet_path)?;
    let d = Document::parse(&raw).map_err(err)?;
    let sheet_root = d.root_element();
    let selection = (mode != ExportMode::All).then(|| RowSelection {
        header: book.header,
        last: book.rows.last().map_or(book.header, |r| r.num),
        kept: letters.keys().copied().collect(),
        // Leave addresses stable for sheets with drawings, formulas, merged cells,
        // or other features whose references aren't just a simple row range.
        compact: !d.descendants().any(|n| n.has_tag_name("f"))
            && !wd.descendants().any(|n| n.has_tag_name("definedName"))
            && sheet_root.children().filter(Node::is_element).all(|n| {
                matches!(
                    n.tag_name().name(),
                    "sheetPr"
                        | "dimension"
                        | "sheetViews"
                        | "sheetFormatPr"
                        | "cols"
                        | "sheetData"
                        | "autoFilter"
                        | "hyperlinks"
                        | "phoneticPr"
                        | "pageMargins"
                        | "pageSetup"
                        | "headerFooter"
                        | "printOptions"
                        | "tableParts"
                )
            }),
    });
    let write_drafts = mode != ExportMode::Failure;
    let columns = [book.body_col, book.subject_col, book.round_col];
    let last = *columns.iter().max().unwrap();
    if write_drafts && last >= 16384 {
        return Err("工作表没有足够的列写入开发信和版本。".into());
    }
    let mut edits = vec![];
    let mut written = 0;
    let sheet_data = sheet_root
        .children()
        .find(|n| n.has_tag_name("sheetData"))
        .ok_or("工作表缺少数据区")?;
    for row in sheet_data.children().filter(|n| n.has_tag_name("row")) {
        let Some(r) = row.attribute("r").and_then(|x| x.parse::<usize>().ok()) else {
            continue;
        };
        if let Some(filter) = &selection
            && !filter.includes(r)
        {
            let replacement = if filter.compact {
                String::new()
            } else {
                let tag = tagged(&raw, row, "row");
                format!("<{tag} r=\"{r}\" hidden=\"1\"/>")
            };
            edits.push((row.range(), replacement));
            continue;
        }
        let record = letters.get(&r);
        let draft_row = r == book.header || record.is_some();
        written += usize::from(draft_row);
        let output_row = selection.as_ref().map_or(r, |filter| filter.position(r));
        if output_row != r {
            set_attr(row, "r", output_row.to_string(), &mut edits);
        }
        if selection.is_some() && record.is_some() {
            set_attr(row, "hidden", "0".into(), &mut edits);
        }
        let children = row
            .children()
            .filter(|n| n.has_tag_name("c"))
            .filter_map(|n| n.attribute("r").map(|v| (col_index(v), n)))
            .collect::<Vec<_>>();
        for &(c, node) in &children {
            if columns.contains(&c) && draft_row {
                if write_drafts {
                    continue; // The replacement cell will use output_row.
                }
                if record.is_some() {
                    edits.push((node.range(), String::new()));
                    continue;
                }
            }
            if output_row != r {
                set_attr(node, "r", format!("{}{output_row}", col(c)), &mut edits);
            }
        }
        if !write_drafts || !draft_row {
            continue;
        }
        let version;
        let values = if let Some((body, subject, round)) = record {
            version = round.map(|n| format!("V{n}")).unwrap_or_default();
            [body.as_str(), subject.as_str(), version.as_str()]
        } else {
            DRAFT_HEADERS
        };
        let mut vals = columns.into_iter().zip(values).collect::<Vec<_>>();
        vals.sort_by_key(|v| v.0);
        for (c, v) in vals {
            let cell = text_cell(&raw, row, output_row, c, v);
            if let Some((_, old)) = children.iter().find(|(i, _)| *i == c) {
                edits.push((old.range(), cell));
            } else {
                let at = match children.iter().find(|(i, _)| *i > c) {
                    Some((_, n)) => n.range().start,
                    None => children
                        .last()
                        .map(|(_, n)| n.range().end)
                        .unwrap_or(closing(&raw, row)?),
                };
                edits.push((at..at, cell));
            }
        }
        if let Some((a, b)) = row.attribute("spans").and_then(|v| v.split_once(':')) {
            set_attr(
                row,
                "spans",
                format!("{a}:{}", b.parse::<usize>().unwrap_or(0).max(last + 1)),
                &mut edits,
            );
        }
    }
    if written != 1 + letters.len() {
        return Err("有结果行无法在原工作表中定位".into());
    }
    if let Some(n) = sheet_root.children().find(|n| n.has_tag_name("dimension")) {
        if let Some(v) = n.attribute("ref") {
            let v = selection
                .as_ref()
                .and_then(|filter| filter.reference(v))
                .unwrap_or_else(|| v.to_owned());
            set_attr(
                n,
                "ref",
                if write_drafts {
                    extend_ref(&v, last)
                } else {
                    v
                },
                &mut edits,
            );
        }
    }
    if let Some(filter) = &selection {
        if let Some(links) = sheet_root.children().find(|n| n.has_tag_name("hyperlinks")) {
            let start = edits.len();
            let mut retained = false;
            for link in links.children().filter(Node::is_element) {
                match link.attribute("ref").and_then(|v| filter.reference(v)) {
                    Some(reference) => {
                        retained = true;
                        set_attr(link, "ref", reference, &mut edits);
                    }
                    None => edits.push((link.range(), String::new())),
                }
            }
            if !retained {
                edits.truncate(start);
                edits.push((links.range(), String::new()));
            }
        }
        if let Some(node) = sheet_root.children().find(|n| n.has_tag_name("autoFilter")) {
            export_filter(node, filter, None, &mut edits);
        }
    }
    let mut parts = HashMap::from([(sheet_path.clone(), changes(&raw, edits)?)]);
    let table_ids = d
        .descendants()
        .filter(|n| n.has_tag_name("tablePart"))
        .filter_map(rid)
        .collect::<Vec<_>>();
    if !table_ids.is_empty() {
        let (dir, base) = sheet_path.rsplit_once('/').ok_or("工作表路径无效")?;
        let rels = relationships(&entry(&mut z, &format!("{dir}/_rels/{base}.rels"))?, dir)?;
        for id in table_ids {
            let p = rels.get(&id).ok_or("表格路径不存在")?;
            let t = entry(&mut z, p)?;
            let td = Document::parse(&t).map_err(err)?;
            let root = td.root_element();
            let refer = root.attribute("ref").ok_or("原表格没有区域")?;
            let (start, end) = refer.split_once(':').unwrap_or((refer, refer));
            let start_row = start
                .trim_start_matches(|c: char| c.is_ascii_alphabetic())
                .parse::<usize>()
                .unwrap_or(0);
            let right = col_index(end);
            let extend = write_drafts
                && start_row == book.header
                && col_index(start) <= 1
                && right >= 13
                && last > right
                && columns.iter().all(|&c| c <= right + columns.len());
            let mut e = vec![];
            if let Some(filter) = &selection {
                if let Some(reference) = filter.reference(refer) {
                    set_attr(
                        root,
                        "ref",
                        if extend {
                            extend_ref(&reference, last)
                        } else {
                            reference
                        },
                        &mut e,
                    );
                }
                if let Some(f) = root.children().find(|n| n.has_tag_name("autoFilter")) {
                    export_filter(f, filter, extend.then_some(last), &mut e);
                }
            }
            if !extend {
                if !e.is_empty() {
                    parts.insert(p.clone(), changes(&t, e)?);
                }
                continue;
            }
            let tc = root
                .children()
                .find(|n| n.has_tag_name("tableColumns"))
                .ok_or("缺少表格列")?;
            let existing = tc
                .children()
                .filter(|n| n.has_tag_name("tableColumn"))
                .collect::<Vec<_>>();
            let mut id = existing
                .iter()
                .filter_map(|n| n.attribute("id")?.parse::<usize>().ok())
                .max()
                .unwrap_or(0);
            let tag = tagged(&t, tc, "tableColumn");
            let mut tail = String::new();
            for c in right + 1..=last {
                id += 1;
                let index = columns
                    .iter()
                    .position(|&column| column == c)
                    .ok_or("原有表格与开发信列之间存在未命名列")?;
                let name = DRAFT_HEADERS[index];
                tail.push_str(&format!("<{tag} id=\"{id}\" name=\"{name}\"/>"));
            }
            let at = closing(&t, tc)?;
            e.push((at..at, tail));
            set_attr(
                tc,
                "count",
                (existing.len() + last - right).to_string(),
                &mut e,
            );
            if selection.is_none() {
                set_attr(root, "ref", extend_ref(refer, last), &mut e);
                if let Some(f) = root.children().find(|n| n.has_tag_name("autoFilter")) {
                    if let Some(v) = f.attribute("ref") {
                        set_attr(f, "ref", extend_ref(v, last), &mut e);
                    }
                }
            }
            parts.insert(p.clone(), changes(&t, e)?);
        }
    }
    let parent = target
        .parent()
        .filter(|p| p.is_dir())
        .ok_or("导出目录不存在")?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(err)?;
    {
        let mut w = ZipWriter::new(tmp.as_file_mut());
        for i in 0..z.len() {
            let f = z.by_index(i).map_err(err)?;
            if let Some(xml) = parts.remove(f.name()) {
                w.start_file(
                    f.name(),
                    SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated),
                )
                .map_err(err)?;
                w.write_all(xml.as_bytes()).map_err(err)?;
            } else {
                w.raw_copy_file(f).map_err(err)?;
            }
        }
        w.finish().map_err(err)?;
    }
    tmp.as_file().sync_all().map_err(err)?;
    tmp.persist(target)
        .map_err(|e| format!("无法保存结果，请关闭已打开的 Excel 副本：{}", e.error))?;
    Ok(())
}

fn export_filter(
    node: Node<'_, '_>,
    rows: &RowSelection,
    last_col: Option<usize>,
    edits: &mut Vec<Edit>,
) {
    if let Some(reference) = node.attribute("ref").and_then(|v| rows.reference(v)) {
        let reference = if let Some(last) = last_col {
            extend_ref(&reference, last)
        } else {
            reference
        };
        set_attr(node, "ref", reference, edits);
        for child in node
            .children()
            .filter(|n| n.has_tag_name("filterColumn") || n.has_tag_name("sortState"))
        {
            edits.push((child.range(), String::new()));
        }
    } else {
        edits.push((node.range(), String::new()));
    }
}
