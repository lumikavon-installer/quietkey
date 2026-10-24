use super::*;
use std::collections::HashSet;

fn header_key(value: &str) -> String {
    value
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '_' | '-' | '.'))
        .flat_map(char::to_lowercase)
        .collect()
}
fn secret_header(value: &str) -> bool {
    matches!(
        header_key(value).as_str(),
        "password" | "passwd" | "passphrase" | "loginpassword" | "密码" | "口令"
    )
}
fn suggest(headers: &[String]) -> CsvMapping {
    let find = |names: &[&str]| {
        headers
            .iter()
            .position(|h| names.contains(&header_key(h).as_str()))
    };
    CsvMapping {
        title: find(&[
            "title",
            "name",
            "account",
            "accountname",
            "entry",
            "标题",
            "名称",
            "账户",
        ]),
        username: find(&[
            "username",
            "user",
            "login",
            "loginname",
            "loginusername",
            "email",
            "用户名",
            "账号",
        ]),
        password: headers.iter().position(|h| secret_header(h)),
        url: find(&[
            "url",
            "website",
            "webaddress",
            "loginuri",
            "uri",
            "网址",
            "网站",
        ]),
        notes: find(&[
            "notes",
            "note",
            "comments",
            "comment",
            "description",
            "备注",
            "说明",
        ]),
        group: find(&[
            "group",
            "groups",
            "folder",
            "path",
            "groupname",
            "分组",
            "文件夹",
        ]),
        expires_at: find(&[
            "expiresat",
            "expirytime",
            "expiration",
            "expiry",
            "expirationdate",
            "到期时间",
            "有效期",
        ]),
    }
}
pub(super) fn parse(
    bytes: &[u8],
    mapping: Option<&CsvMapping>,
) -> Result<ParsedImport, ImportError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| ImportError::MalformedCsv)?
        .trim_start_matches('\u{feff}');
    validate_quotes(text.as_bytes())?;
    let mut reader = ::csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(text.as_bytes());
    let header = reader.headers().map_err(|_| ImportError::MalformedCsv)?;
    if header.is_empty() || header.len() > MAX_COLUMNS {
        return Err(ImportError::InvalidCsvHeaders);
    }
    let headers: Vec<String> = header.iter().map(|s| s.trim().to_owned()).collect();
    let mut unique = HashSet::new();
    if headers.iter().any(|s| {
        s.len() > 512
            || s.contains('\0')
            || header_key(s).is_empty()
            || !unique.insert(header_key(s))
    }) {
        return Err(ImportError::InvalidCsvHeaders);
    }
    let suggested = suggest(&headers);
    let selected = mapping.cloned().unwrap_or_else(|| suggested.clone());
    let assignments = [
        selected.title,
        selected.username,
        selected.password,
        selected.url,
        selected.notes,
        selected.group,
        selected.expires_at,
    ];
    let mut assigned = HashSet::new();
    if assignments
        .iter()
        .flatten()
        .any(|i| *i >= headers.len() || !assigned.insert(*i))
    {
        return Err(ImportError::InvalidMapping);
    }
    let visible = [
        selected.title,
        selected.username,
        selected.url,
        selected.notes,
        selected.group,
        selected.expires_at,
    ];
    if visible
        .iter()
        .flatten()
        .any(|i| secret_header(&headers[*i]) || selected.password == Some(*i))
    {
        return Err(ImportError::InvalidMapping);
    }
    let mut output = ParsedImport {
        headers,
        suggested_mapping: Some(suggested),
        ..Default::default()
    };
    let mut groups = BTreeSet::new();
    let mut skipped_columns = false;
    if selected.title.is_none() {
        issue(
            &mut output,
            0,
            "Choose the title column and confirm the field mapping before importing.",
        );
    }
    for (index, record) in reader.records().enumerate() {
        let record = record.map_err(|_| ImportError::MalformedCsv)?;
        if record.iter().all(|s| s.trim().is_empty()) {
            continue;
        }
        output.total += 1;
        if output.total > MAX_ENTRIES {
            return Err(ImportError::ResourceLimit);
        }
        let row = index + 2;
        if record.len() != output.headers.len() {
            issue(
                &mut output,
                row,
                "The row has a different number of columns from the header.",
            );
            continue;
        }
        if record.iter().any(|s| s.len() > MAX_FIELD_BYTES) {
            return Err(ImportError::ResourceLimit);
        }
        skipped_columns |= record
            .iter()
            .enumerate()
            .any(|(i, value)| !assigned.contains(&i) && !value.is_empty());
        if selected.title.is_none() {
            continue;
        }
        let get = |column: Option<usize>| column.and_then(|i| record.get(i)).unwrap_or("");
        let expires_at = match expiry(get(selected.expires_at)) {
            Ok(v) => v,
            Err(()) => {
                issue(
                    &mut output,
                    row,
                    "The entry has an invalid expiry timestamp.",
                );
                continue;
            }
        };
        let path: Vec<String> = get(selected.group)
            .split('/')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if path.len() > MAX_GROUP_DEPTH {
            return Err(ImportError::ResourceLimit);
        }
        add_entry(
            &mut output,
            &mut groups,
            ImportEntry {
                metadata: None,
                row,
                title: get(selected.title).trim().into(),
                username: get(selected.username).into(),
                password: Zeroizing::new(get(selected.password).into()),
                url: get(selected.url).trim().into(),
                notes: get(selected.notes).into(),
                group_path: path,
                expires_at,
            },
        )?;
    }
    if skipped_columns {
        issue(&mut output, 0, "Unmapped CSV columns, including custom fields, TOTP or source timestamps, are not migrated. Keep the original export.");
    }
    output.groups = groups.into_iter().collect();
    Ok(output)
}
// The CSV library is intentionally permissive. Refuse malformed quote repair and
// cap columns/raw fields BEFORE its record buffers can grow from adversarial CSV.
fn validate_quotes(bytes: &[u8]) -> Result<(), ImportError> {
    #[derive(Clone, Copy)]
    enum State {
        Start,
        Plain,
        Quoted,
        Closed,
    }
    let mut state = State::Start;
    let (mut columns, mut field_bytes, mut line_events) = (1usize, 0usize, 0usize);
    for byte in bytes {
        field_bytes += 1;
        if field_bytes > MAX_FIELD_BYTES * 2 + 2 {
            return Err(ImportError::ResourceLimit);
        }
        let outside = !matches!(state, State::Quoted);
        if outside && *byte == b',' {
            columns += 1;
            field_bytes = 0;
            state = State::Start;
        } else if outside && matches!(*byte, b'\r' | b'\n') {
            line_events += 1;
            columns = 1;
            field_bytes = 0;
            state = State::Start;
        } else {
            state = match (state, *byte) {
                (State::Start, b'"') => State::Quoted,
                (State::Start, _) => State::Plain,
                (State::Plain, b'"') => return Err(ImportError::MalformedCsv),
                (State::Quoted, b'"') => State::Closed,
                (State::Closed, b'"') => State::Quoted,
                (State::Closed, _) => return Err(ImportError::MalformedCsv),
                (state, _) => state,
            };
        }
        if columns > MAX_COLUMNS || line_events > MAX_ENTRIES * 4 {
            return Err(ImportError::ResourceLimit);
        }
    }
    if matches!(state, State::Quoted) {
        return Err(ImportError::MalformedCsv);
    }
    Ok(())
}
