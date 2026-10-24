use super::*;
use quick_xml::{
    events::{BytesDecl, BytesStart, Event},
    Reader,
};
use std::collections::BTreeMap;
use zeroize::Zeroize;

struct Frame {
    name: String,
    text: Zeroizing<String>,
}
struct Group {
    depth: usize,
    name: Option<String>,
}
#[derive(Default)]
struct Entry {
    depth: usize,
    fields: BTreeMap<String, Zeroizing<String>>,
    key: Option<String>,
    value: Zeroizing<String>,
    value_seen: bool,
    times_seen: bool,
    expires_seen: bool,
    expiry_seen: bool,
    expires: bool,
    expiry: String,
}
pub(super) fn parse(bytes: &[u8]) -> Result<ParsedImport, ImportError> {
    if bytes.len() > MAX_XML_BYTES {
        return Err(ImportError::ResourceLimit);
    }
    let utf8 = std::str::from_utf8(bytes).map_err(|_| ImportError::MalformedXml)?;
    if !utf8.chars().all(legal_xml_char) {
        return Err(ImportError::MalformedXml);
    }
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().check_end_names = true;
    reader.config_mut().check_comments = true;
    let mut frames: Vec<Frame> = Vec::new();
    let mut stack: Vec<Group> = Vec::new();
    let mut entry: Option<Entry> = None;
    let mut output = ParsedImport::default();
    let mut groups = BTreeSet::new();
    let (mut document_seen, mut document_closed, mut root_seen, mut declaration_seen) =
        (false, false, false, false);
    let (mut events, mut group_count, mut entry_count) = (0usize, 0usize, 0usize);
    let mut skipped = false;
    loop {
        events += 1;
        if events > 500_000 {
            return Err(ImportError::ResourceLimit);
        }
        let event = reader.read_event().map_err(|_| ImportError::MalformedXml)?;
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(start) | Event::Empty(start) => {
                if frames.len() >= MAX_XML_DEPTH {
                    return Err(ImportError::ResourceLimit);
                }
                inspect_attributes(&start)?;
                let name = start.name().as_ref().to_owned();
                let parent = frames.last().map(|f| f.name.as_str());
                placement(&name, &frames, &stack, entry.as_ref())?;
                if frames.is_empty() {
                    if empty || document_seen || document_closed || name != "KeePassFile" {
                        return Err(ImportError::UnsupportedXml);
                    }
                    document_seen = true;
                }
                if matches!(
                    parent,
                    Some("Value" | "Key" | "Name" | "Expires" | "ExpiryTime")
                ) {
                    return Err(ImportError::MalformedXml);
                }
                if name == "Root" {
                    if root_seen {
                        return Err(ImportError::MalformedXml);
                    }
                    root_seen = true;
                }
                if name == "Group" {
                    group_count += 1;
                    if group_count > MAX_GROUPS || stack.len() >= MAX_GROUP_DEPTH {
                        return Err(ImportError::ResourceLimit);
                    }
                    if stack.last().is_some_and(|g| g.name.is_none()) {
                        return Err(ImportError::MalformedXml);
                    }
                    if empty {
                        issue(&mut output, 0, "An unnamed empty group was not imported.");
                    } else {
                        stack.push(Group {
                            depth: frames.len() + 1,
                            name: None,
                        });
                    }
                }
                if name == "Entry" {
                    entry_count += 1;
                    if entry_count > 20_000 {
                        return Err(ImportError::ResourceLimit);
                    }
                }
                if name == "Entry" && parent == Some("Group") && entry.is_none() {
                    if stack.is_empty() || stack.last().is_some_and(|g| g.name.is_none()) {
                        return Err(ImportError::MalformedXml);
                    }
                    output.total += 1;
                    if output.total > MAX_ENTRIES {
                        return Err(ImportError::ResourceLimit);
                    }
                    if empty {
                        let row = output.total;
                        issue(&mut output, row, "The entry has no title.");
                    } else {
                        entry = Some(Entry {
                            depth: frames.len() + 1,
                            ..Default::default()
                        });
                    }
                }
                if matches!(
                    name.as_str(),
                    "History" | "Binary" | "AutoType" | "CustomData" | "CustomIcons" | "Tags"
                ) {
                    skipped = true;
                }
                if empty && name == "Name" && parent == Some("Group") && entry.is_none() {
                    let group = stack.last_mut().ok_or(ImportError::MalformedXml)?;
                    if group.depth != frames.len() || group.name.is_some() {
                        return Err(ImportError::MalformedXml);
                    }
                    group.name = Some(String::new());
                }
                if let Some(current) = entry.as_mut() {
                    if name == "Times" && frames.len() == current.depth {
                        if current.times_seen {
                            return Err(ImportError::MalformedXml);
                        }
                        current.times_seen = true;
                    }
                    if name == "String" && frames.len() == current.depth {
                        if empty {
                            return Err(ImportError::MalformedXml);
                        }
                        current.key = None;
                        current.value.zeroize();
                        current.value_seen = false;
                    }
                    if empty && frames.len() == current.depth + 1 {
                        if parent == Some("String") {
                            match name.as_str() {
                                "Key" => {
                                    if current.key.is_some() {
                                        return Err(ImportError::MalformedXml);
                                    }
                                    current.key = Some(String::new());
                                }
                                "Value" => {
                                    if current.value_seen {
                                        return Err(ImportError::MalformedXml);
                                    }
                                    current.value_seen = true;
                                    current.value.zeroize();
                                }
                                _ => {}
                            }
                        }
                        if parent == Some("Times")
                            && matches!(name.as_str(), "Expires" | "ExpiryTime")
                        {
                            return Err(ImportError::MalformedXml);
                        }
                    }
                }
                if !empty {
                    frames.push(Frame {
                        name,
                        text: Zeroizing::new(String::new()),
                    });
                    if frames.len() > MAX_XML_DEPTH {
                        return Err(ImportError::ResourceLimit);
                    }
                }
            }
            Event::End(end) => {
                let frame = frames.pop().ok_or(ImportError::MalformedXml)?;
                if frame.name != end.name().as_ref() {
                    return Err(ImportError::MalformedXml);
                }
                let depth = frames.len() + 1;
                let parent = frames.last().map(|f| f.name.as_str());
                if frame.name == "Name" && parent == Some("Group") && entry.is_none() {
                    let group = stack.last_mut().ok_or(ImportError::MalformedXml)?;
                    if group.depth != frames.len() || group.name.is_some() {
                        return Err(ImportError::MalformedXml);
                    }
                    if frame.text.len() > 512 {
                        return Err(ImportError::ResourceLimit);
                    }
                    group.name = Some(frame.text.to_string());
                }
                if let Some(current) = entry.as_mut() {
                    if depth == current.depth + 2 && parent == Some("String") {
                        match frame.name.as_str() {
                            "Key" => {
                                if current.key.is_some() {
                                    return Err(ImportError::MalformedXml);
                                }
                                current.key = Some(frame.text.to_string());
                            }
                            "Value" => {
                                if current.value_seen {
                                    return Err(ImportError::MalformedXml);
                                }
                                current.value_seen = true;
                                current.value.zeroize();
                                current.value.push_str(&frame.text);
                            }
                            _ => {}
                        }
                    } else if depth == current.depth + 1 && frame.name == "String" {
                        let key = current.key.take().ok_or(ImportError::MalformedXml)?;
                        if !current.value_seen || current.fields.contains_key(&key) {
                            return Err(ImportError::MalformedXml);
                        }
                        if current.fields.len() >= 128 {
                            return Err(ImportError::ResourceLimit);
                        }
                        if !matches!(
                            key.as_str(),
                            "Title" | "UserName" | "Password" | "URL" | "Notes"
                        ) {
                            skipped = true;
                        }
                        current
                            .fields
                            .insert(key, std::mem::take(&mut current.value));
                    } else if depth == current.depth + 2 && parent == Some("Times") {
                        match frame.name.as_str() {
                            "Expires" => {
                                if current.expires_seen {
                                    return Err(ImportError::MalformedXml);
                                }
                                current.expires_seen = true;
                                current.expires = match frame.text.trim() {
                                    "True" | "true" | "1" => true,
                                    "False" | "false" | "0" => false,
                                    _ => return Err(ImportError::MalformedXml),
                                };
                            }
                            "ExpiryTime" => {
                                if current.expiry_seen {
                                    return Err(ImportError::MalformedXml);
                                }
                                current.expiry_seen = true;
                                current.expiry = frame.text.to_string();
                            }
                            _ => {}
                        }
                    }
                }
                if frame.name == "Entry" && entry.as_ref().is_some_and(|e| e.depth == depth) {
                    let mut current = entry.take().ok_or(ImportError::MalformedXml)?;
                    let row = output.total;
                    let expires_at = if current.expires {
                        match expiry(&current.expiry) {
                            Ok(Some(value)) => Some(value),
                            _ => {
                                issue(
                                    &mut output,
                                    row,
                                    "The entry has an invalid expiry timestamp.",
                                );
                                continue;
                            }
                        }
                    } else {
                        None
                    };
                    let mut take = |key: &str| current.fields.remove(key).unwrap_or_default();
                    let candidate = ImportEntry {
                        metadata: None,
                        row,
                        title: take("Title").trim().into(),
                        username: take("UserName").to_string(),
                        password: take("Password"),
                        url: take("URL").trim().into(),
                        notes: take("Notes").to_string(),
                        group_path: group_path(&stack),
                        expires_at,
                    };
                    add_entry(&mut output, &mut groups, candidate)?;
                }
                if frame.name == "Group"
                    && entry.is_none()
                    && stack.last().is_some_and(|g| g.depth == depth)
                {
                    if stack.last().is_some_and(|g| g.name.is_none()) {
                        return Err(ImportError::MalformedXml);
                    }
                    remember_group(&mut groups, &group_path(&stack))?;
                    stack.pop();
                }
                if frames.is_empty() {
                    document_closed = true;
                }
            }
            Event::Text(text) => {
                if text.as_ref().contains("]]>") {
                    return Err(ImportError::MalformedXml);
                }
                let content = text.xml10_content();
                let content = quick_xml::escape::unescape(&content)
                    .map_err(|_| ImportError::UnsupportedXml)?;
                append(&mut frames, &content)?;
            }
            Event::CData(text) => {
                if frames.is_empty() {
                    return Err(ImportError::MalformedXml);
                }
                append(&mut frames, &text.xml10_content())?;
            }
            Event::GeneralRef(reference) => {
                if frames.is_empty() {
                    return Err(ImportError::MalformedXml);
                }
                if let Some(c) = reference
                    .resolve_char_ref()
                    .map_err(|_| ImportError::MalformedXml)?
                {
                    let mut buffer = [0; 4];
                    append(&mut frames, c.encode_utf8(&mut buffer))?;
                } else {
                    append(
                        &mut frames,
                        match reference.as_ref() {
                            "amp" => "&",
                            "lt" => "<",
                            "gt" => ">",
                            "quot" => "\"",
                            "apos" => "'",
                            _ => return Err(ImportError::UnsupportedXml),
                        },
                    )?;
                }
            }
            Event::Decl(decl) => {
                if !bytes
                    .strip_prefix(&[0xef, 0xbb, 0xbf])
                    .unwrap_or(bytes)
                    .starts_with(b"<?xml")
                {
                    return Err(ImportError::MalformedXml);
                }
                validate_declaration(&decl)?;
                if declaration_seen
                    || document_seen
                    || decl
                        .version()
                        .map_err(|_| ImportError::MalformedXml)?
                        .as_ref()
                        != "1.0"
                {
                    return Err(ImportError::MalformedXml);
                }
                declaration_seen = true;
                if let Some(encoding) = decl.encoding() {
                    if !encoding
                        .map_err(|_| ImportError::MalformedXml)?
                        .eq_ignore_ascii_case("utf-8")
                    {
                        return Err(ImportError::MalformedXml);
                    }
                }
            }
            Event::DocType(_) | Event::PI(_) => return Err(ImportError::UnsupportedXml),
            Event::Comment(comment) => {
                if comment.len() > MAX_FIELD_BYTES {
                    return Err(ImportError::ResourceLimit);
                }
            }
            Event::Eof => break,
        }
    }
    if !document_seen
        || !document_closed
        || !root_seen
        || !frames.is_empty()
        || !stack.is_empty()
        || entry.is_some()
    {
        return Err(ImportError::MalformedXml);
    }
    if skipped {
        feature_warning(&mut output);
    }
    output.groups = groups.into_iter().collect();
    Ok(output)
}
fn placement(
    name: &str,
    frames: &[Frame],
    groups: &[Group],
    entry: Option<&Entry>,
) -> Result<(), ImportError> {
    let parent = frames.last().map(|f| f.name.as_str());
    let direct_group =
        parent == Some("Group") && groups.last().is_some_and(|g| g.depth == frames.len());
    let valid = match name {
        "KeePassFile" => frames.is_empty(),
        "Root" => frames.len() == 1 && parent == Some("KeePassFile"),
        "Group" => {
            entry.is_none() && (direct_group || (frames.len() == 2 && parent == Some("Root")))
        }
        "Entry" => {
            (entry.is_none() && direct_group)
                || (parent == Some("History") && entry.is_some_and(|e| frames.len() == e.depth + 1))
        }
        "History" => parent == Some("Entry") && entry.is_some_and(|e| frames.len() == e.depth),
        _ => true,
    };
    if valid {
        Ok(())
    } else {
        Err(ImportError::MalformedXml)
    }
}
fn group_path(groups: &[Group]) -> Vec<String> {
    groups
        .iter()
        .filter_map(|g| g.name.as_ref())
        .filter(|s| !s.is_empty())
        .cloned()
        .collect()
}
fn append(frames: &mut [Frame], text: &str) -> Result<(), ImportError> {
    if !text.chars().all(legal_xml_char) {
        return Err(ImportError::MalformedXml);
    }
    if let Some(frame) = frames.last_mut() {
        if frame
            .text
            .len()
            .checked_add(text.len())
            .is_none_or(|n| n > MAX_FIELD_BYTES)
        {
            return Err(ImportError::ResourceLimit);
        }
        frame.text.push_str(text);
    } else if !text.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n')) {
        return Err(ImportError::MalformedXml);
    }
    Ok(())
}
fn legal_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\r' | '\n' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}
fn name_ok(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c == '_' || c.is_alphabetic())
        && chars.all(|c| c == '_' || c == '-' || c == '.' || c.is_alphanumeric())
}
fn inspect_attributes(start: &BytesStart<'_>) -> Result<(), ImportError> {
    if start.name().as_ref().contains(':') {
        return Err(ImportError::UnsupportedXml);
    }
    if start.name().as_ref().len() > 256 || start.len() > 256 * 1024 {
        return Err(ImportError::ResourceLimit);
    }
    if !name_ok(start.name().as_ref()) {
        return Err(ImportError::MalformedXml);
    }
    for (index, attr) in start.attributes().enumerate() {
        if index >= 32 {
            return Err(ImportError::ResourceLimit);
        }
        let attr = attr.map_err(|_| ImportError::MalformedXml)?;
        if attr.value.contains('<') {
            return Err(ImportError::MalformedXml);
        }
        if attr.value.len() > MAX_FIELD_BYTES || attr.key.as_ref().len() > 256 {
            return Err(ImportError::ResourceLimit);
        }
        if attr.key.as_ref().starts_with("xmlns") || attr.key.as_ref().contains(':') {
            return Err(ImportError::UnsupportedXml);
        }
        if !name_ok(attr.key.as_ref()) {
            return Err(ImportError::MalformedXml);
        }
        let value = attr
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|_| ImportError::MalformedXml)?;
        if !value.chars().all(legal_xml_char) {
            return Err(ImportError::MalformedXml);
        }
        if attr.key.as_ref() == "Protected" {
            if value.trim().eq_ignore_ascii_case("true") || value.trim() == "1" {
                return Err(ImportError::ProtectedXml);
            }
            if !value.trim().eq_ignore_ascii_case("false") && value.trim() != "0" {
                return Err(ImportError::MalformedXml);
            }
        }
    }
    Ok(())
}

fn validate_declaration(decl: &BytesDecl<'_>) -> Result<(), ImportError> {
    if decl.len() > 1024 {
        return Err(ImportError::ResourceLimit);
    }
    let start = BytesStart::from_content(decl.as_ref(), 3);
    let mut seen_standalone = false;
    for (index, attr) in start.attributes().enumerate() {
        let attr = attr.map_err(|_| ImportError::MalformedXml)?;
        let valid = match attr.key.as_ref() {
            "version" => index == 0 && attr.value.as_ref() == "1.0",
            "encoding" => {
                index == 1 && !seen_standalone && attr.value.eq_ignore_ascii_case("utf-8")
            }
            "standalone" => {
                seen_standalone = true;
                matches!(index, 1 | 2) && matches!(attr.value.as_ref(), "yes" | "no")
            }
            _ => false,
        };
        if !valid {
            return Err(ImportError::MalformedXml);
        }
    }
    Ok(())
}
