//! M03 標準 CSV／JSON 純解析與格式化；無 Axum、無資料庫、無浮點金額運算。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::Value;

pub const MAX_IMPORT_ROWS: usize = 50_000;
pub const MAX_FIELD_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    Csv,
    Json,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRow {
    /// CSV：實體行號（header = 1，首筆資料 = 2）；JSON：陣列 1-based position。
    pub row_number: usize,
    pub values: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedFile {
    pub headers: Vec<String>,
    pub rows: Vec<RawRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub code: &'static str,
    pub message: String,
}

impl ParseError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}：{}", self.code, self.message)
    }
}

impl std::error::Error for ParseError {}

pub fn parse(format: ImportFormat, bytes: &[u8]) -> Result<ParsedFile, ParseError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| ParseError::new("INVALID_ENCODING", "匯入內容必須是合法 UTF-8"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let parsed = match format {
        ImportFormat::Csv => parse_csv(text)?,
        ImportFormat::Json => parse_json(text)?,
    };
    if parsed.rows.is_empty() {
        return Err(ParseError::new(
            "EMPTY_IMPORT",
            "匯入檔至少需要一筆資料（只有 header 或空陣列不可匯入）",
        ));
    }
    Ok(parsed)
}

fn check_len(value: &str) -> Result<(), ParseError> {
    if value.len() > MAX_FIELD_BYTES {
        Err(ParseError::new(
            "FIELD_TOO_LARGE",
            format!("單一欄位不可超過 {MAX_FIELD_BYTES} bytes"),
        ))
    } else {
        Ok(())
    }
}

fn check_rows(rows: usize) -> Result<(), ParseError> {
    if rows > MAX_IMPORT_ROWS {
        Err(ParseError::new(
            "TOO_MANY_ROWS",
            format!("單批不可超過 {MAX_IMPORT_ROWS} 行"),
        ))
    } else {
        Ok(())
    }
}

fn parse_csv(text: &str) -> Result<ParsedFile, ParseError> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(false)
        .from_reader(text.as_bytes());
    let headers = reader
        .headers()
        .map_err(|error| ParseError::new("INVALID_CSV", error.to_string()))?
        .clone();
    let mut unique = BTreeSet::new();
    let mut names = Vec::new();
    for header in &headers {
        check_len(header)?;
        let header = header.trim();
        if header.is_empty() {
            return Err(ParseError::new("MISSING_COLUMN", "欄名不可為空"));
        }
        if !unique.insert(header.to_string()) {
            return Err(ParseError::new(
                "DUPLICATE_COLUMN",
                format!("重複欄名：{header}"),
            ));
        }
        names.push(header.to_string());
    }
    let newline_offsets = text
        .match_indices('\n')
        .map(|(offset, _)| offset)
        .collect::<Vec<_>>();
    let mut rows = Vec::new();
    for (index, record) in reader.records().enumerate() {
        check_rows(index + 1)?;
        let record = record
            .map_err(|error| ParseError::new("INVALID_CSV", format!("CSV 行格式錯誤：{error}")))?;
        let row_number = record.position().map_or(index + 2, |position| {
            // 以 record 起始 byte 對照原始文字，CRLF／BOM／引號內跳行都保持實體行號。
            let byte = position.byte() as usize;
            // CRLF 的 record position 可落在 '\n' 本身，因此使用 <=。
            newline_offsets.partition_point(|offset| *offset <= byte) + 1
        });
        let mut values = BTreeMap::new();
        for (header, value) in names.iter().zip(record.iter()) {
            check_len(value)?;
            values.insert(header.clone(), value.to_string());
        }
        rows.push(RawRow { row_number, values });
    }
    Ok(ParsedFile {
        headers: names,
        rows,
    })
}

fn scalar(value: &Value) -> Result<String, ParseError> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(number) => Ok(number.to_string()),
        Value::Bool(value) => Ok(value.to_string()),
        Value::Null => Ok(String::new()),
        _ => Err(ParseError::new(
            "INVALID_FIELD",
            "標準欄位只接受字串、數字、布林或 null",
        )),
    }
}

fn parse_json(text: &str) -> Result<ParsedFile, ParseError> {
    let value: Value = serde_json::from_str(text)
        .map_err(|error| ParseError::new("INVALID_JSON", format!("JSON 格式錯誤：{error}")))?;
    let array = value
        .as_array()
        .ok_or_else(|| ParseError::new("INVALID_JSON_SHAPE", "JSON 頂層必須是資料列陣列"))?;
    check_rows(array.len())?;
    let mut rows = Vec::with_capacity(array.len());
    let mut headers = BTreeSet::new();
    for (index, row) in array.iter().enumerate() {
        let object = row.as_object().ok_or_else(|| {
            ParseError::new(
                "INVALID_ROW",
                format!("JSON 第 {} 筆必須是 object", index + 1),
            )
        })?;
        let mut values = BTreeMap::new();
        for (key, value) in object {
            check_len(key)?;
            if key == "custom_fields" {
                let fields = value.as_object().ok_or_else(|| {
                    ParseError::new("INVALID_FIELD", "custom_fields 必須是 JSON object")
                })?;
                for (field, value) in fields {
                    let flattened = format!("custom_fields.{field}");
                    let value = scalar(value)?;
                    check_len(&value)?;
                    headers.insert(flattened.clone());
                    values.insert(flattened, value);
                }
            } else {
                let value = scalar(value)?;
                check_len(&value)?;
                headers.insert(key.clone());
                values.insert(key.clone(), value);
            }
        }
        rows.push(RawRow {
            row_number: index + 1,
            values,
        });
    }
    Ok(ParsedFile {
        headers: headers.into_iter().collect(),
        rows,
    })
}

/// 標準匯出統一 UTF-8 **without BOM**；csv crate 負責引號、CRLF 與跳行。
pub fn render_csv(headers: &[String], rows: &[RawRow]) -> Result<Vec<u8>, ParseError> {
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    writer
        .write_record(headers)
        .map_err(|error| ParseError::new("CSV_RENDER_ERROR", error.to_string()))?;
    for row in rows {
        writer
            .write_record(
                headers
                    .iter()
                    .map(|header| row.values.get(header).map_or("", String::as_str)),
            )
            .map_err(|error| ParseError::new("CSV_RENDER_ERROR", error.to_string()))?;
    }
    writer
        .into_inner()
        .map_err(|error| ParseError::new("CSV_RENDER_ERROR", error.to_string()))
}
