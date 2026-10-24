//! Bounded validation and source-order protected-stream consumption for imports.
use super::ParseXmlError;
use crate::{compression::Compression, crypt::ciphers::Cipher, db::Value};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use quick_xml::{
    events::{BytesStart, BytesText, Event},
    Reader, Writer, XmlVersion,
};
use std::io::Write;
use zeroize::Zeroizing;

const MAX_SCALAR: usize = 128 * 1024;
const MAX_NORMALIZED: usize = 96 * 1024 * 1024;
pub(super) const KEY_PREFIX: &str = "QuietKeyInternalBase64:";
const INTERNAL: &str = "QuietKeyNormalized";
fn malformed() -> ParseXmlError {
    ParseXmlError::InvalidImportStructure
}
fn limit() -> ParseXmlError {
    ParseXmlError::ImportResourceLimit
}
fn legal(c: char) -> bool {
    matches!(c, '\t'|'\n'|'\r'|'\u{20}'..='\u{D7FF}'|'\u{E000}'..='\u{FFFD}'|'\u{10000}'..='\u{10FFFF}')
}
fn name_ok(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next().is_some_and(|c| c == '_' || c.is_alphabetic())
        && cs.all(|c| c == '_' || c == '-' || c == '.' || c.is_alphanumeric())
}
fn text_of(event: &Event<'_>) -> Result<Option<Zeroizing<String>>, ParseXmlError> {
    let raw_len = match event {
        Event::Text(t) => t.len(),
        Event::CData(t) => t.len(),
        Event::GeneralRef(t) => t.len(),
        _ => 0,
    };
    if raw_len > MAX_SCALAR {
        return Err(limit());
    }
    let s = match event {
        Event::Text(t) => {
            if t.contains("]]>") {
                return Err(malformed());
            }
            t.xml_content(XmlVersion::Implicit1_0).into_owned()
        }
        Event::CData(t) => t.xml_content(XmlVersion::Implicit1_0).into_owned(),
        Event::GeneralRef(r) => {
            if let Some(c) = r.resolve_char_ref().map_err(|_| malformed())? {
                c.to_string()
            } else {
                match &**r {
                    "lt" => "<",
                    "gt" => ">",
                    "amp" => "&",
                    "apos" => "'",
                    "quot" => "\"",
                    _ => return Err(malformed()),
                }
                .to_owned()
            }
        }
        _ => return Ok(None),
    };
    let s = Zeroizing::new(s);
    if !s.chars().all(legal) {
        return Err(malformed());
    }
    Ok(Some(s))
}
#[derive(Default)]
struct Frame {
    name: String,
    scalar: usize,
    separators: usize,
    header_hash: bool,
    text: Zeroizing<String>,
}
fn attrs(start: &BytesStart<'_>) -> Result<(bool, bool), ParseXmlError> {
    if start.len() > 256 * 1024 {
        return Err(limit());
    }
    let mut protected = false;
    let mut compressed = false;
    for (n, a) in start.attributes().enumerate() {
        if n >= 32 {
            return Err(limit());
        }
        let a = a.map_err(|_| malformed())?;
        let key = a.key.as_ref();
        if key.len() > 256 {
            return Err(limit());
        }
        if !name_ok(key) || key == "xmlns" || key.starts_with("QuietKey") {
            return Err(malformed());
        }
        if a.value.contains('<') {
            return Err(malformed());
        }
        let val = a
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|_| malformed())?;
        if val.len() > MAX_SCALAR {
            return Err(limit());
        }
        if !val.chars().all(legal) {
            return Err(malformed());
        }
        if key == "Protected" || key == "Compressed" {
            let flag = match val.as_ref() {
                "True" => true,
                "False" => false,
                _ => return Err(malformed()),
            };
            if key == "Protected" {
                protected = flag;
            } else {
                compressed = flag;
            }
        }
    }
    Ok((protected, compressed))
}
fn field_kind(path: &[String], name: &str) -> u8 {
    let last = path.last().map(String::as_str);
    if matches!(name, "Value" | "Key")
        && last == Some("String")
        && path.iter().rev().nth(1).map(String::as_str) == Some("Entry")
    {
        if name == "Value" {
            1
        } else {
            2
        }
    } else if name == "Binary"
        && path
            .iter()
            .map(String::as_str)
            .eq(["KeePassFile", "Meta", "Binaries"])
    {
        3
    } else {
        0
    }
}
/// Validate before serde allocates an object tree. Returns the encrypted XML's HeaderHash.
fn validate(data: &[u8]) -> Result<Option<Zeroizing<Vec<u8>>>, ParseXmlError> {
    if data.len() > crate::compression::MAX_DECOMPRESSED {
        return Err(limit());
    }
    let xml = std::str::from_utf8(data).map_err(|_| malformed())?;
    if !xml.chars().all(legal) {
        return Err(malformed());
    }
    let mut reader = Reader::from_str(xml);
    reader.config_mut().check_comments = true;
    let mut stack: Vec<Frame> = Vec::new();
    let mut roots = 0usize;
    let mut groups = 0usize;
    let mut entries = 0usize;
    let mut events = 0usize;
    let mut declared = false;
    let mut hash = None;
    let mut hash_seen = false;
    loop {
        let event = reader.read_event().map_err(|_| malformed())?;
        events += 1;
        if events > 500_000 {
            return Err(limit());
        }
        match &event {
            Event::Start(s) | Event::Empty(s) => {
                let name = s.name().as_ref().to_owned();
                if name.len() > 256 || stack.len() >= 64 {
                    return Err(limit());
                }
                if !name_ok(&name) {
                    return Err(malformed());
                }
                let (protected, _) = attrs(s)?;
                let path: Vec<String> = stack.iter().map(|f| f.name.clone()).collect();
                if stack.last().is_some_and(|f| f.header_hash)
                    || path.last().is_some_and(|n| {
                        matches!(n.as_str(), "Value" | "Key")
                            && path.iter().rev().nth(1).map(String::as_str) == Some("String")
                    })
                    || path.iter().map(String::as_str).eq([
                        "KeePassFile",
                        "Meta",
                        "Binaries",
                        "Binary",
                    ])
                {
                    return Err(malformed());
                }
                if protected && !matches!(field_kind(&path, &name), 1 | 3) {
                    return Err(malformed());
                }
                if stack.is_empty() {
                    roots += 1;
                    if roots != 1 || name != "KeePassFile" {
                        return Err(malformed());
                    }
                }
                let parent = path.last().map(String::as_str);
                if name == "Group" {
                    groups += 1;
                    if groups > 2_000 {
                        return Err(limit());
                    }
                    if !matches!(parent, Some("Root" | "Group")) {
                        return Err(malformed());
                    }
                }
                if name == "Entry" {
                    entries += 1;
                    if entries > 20_000 {
                        return Err(limit());
                    }
                    if !matches!(parent, Some("Group" | "History")) {
                        return Err(malformed());
                    }
                }
                if name == "History"
                    && (parent != Some("Entry") || path.iter().any(|n| n == "History"))
                {
                    return Err(malformed());
                }
                let is_hash = name == "HeaderHash"
                    && path.iter().map(String::as_str).eq(["KeePassFile", "Meta"]);
                if is_hash {
                    if hash_seen {
                        return Err(malformed());
                    }
                    hash_seen = true;
                }
                let frame = Frame {
                    name,
                    header_hash: is_hash,
                    ..Default::default()
                };
                if matches!(event, Event::Empty(_)) {
                    if is_hash {
                        return Err(malformed());
                    }
                } else {
                    stack.push(frame);
                }
            }
            Event::End(e) => {
                let frame = stack.pop().ok_or_else(malformed)?;
                if frame.name != e.name().as_ref() {
                    return Err(malformed());
                }
                if frame.header_hash {
                    let bytes = Zeroizing::new(
                        STANDARD
                            .decode(frame.text.trim())
                            .map_err(|_| malformed())?,
                    );
                    if bytes.len() != 32 {
                        return Err(malformed());
                    }
                    hash = Some(bytes);
                }
            }
            Event::Decl(d) => {
                if declared
                    || events != 1
                    || roots != 0
                    || !stack.is_empty()
                    || d.version().map_err(|_| malformed())?.as_ref() != "1.0"
                {
                    return Err(malformed());
                }
                if d.len() > 256 * 1024 {
                    return Err(limit());
                }
                let declaration = BytesStart::from_content(d.as_ref(), 3);
                let mut position = 0usize;
                for a in declaration.attributes() {
                    let a = a.map_err(|_| malformed())?;
                    let next = match a.key.as_ref() {
                        "version" => 1,
                        "encoding" => 2,
                        "standalone" => 3,
                        _ => return Err(malformed()),
                    };
                    if next <= position || (position == 0 && next != 1) {
                        return Err(malformed());
                    }
                    // Declaration pseudo-attributes cannot contain XML references.
                    let value = a.value;
                    if (next == 1 && value != "1.0")
                        || (next == 2 && !value.eq_ignore_ascii_case("utf-8"))
                        || (next == 3 && !matches!(value.as_ref(), "yes" | "no"))
                    {
                        return Err(malformed());
                    }
                    position = next;
                }
                declared = true;
            }
            Event::PI(_) | Event::DocType(_) => return Err(malformed()),
            Event::Comment(c) => {
                if c.len() > MAX_SCALAR {
                    return Err(limit());
                }
            }
            Event::Eof => {
                if !stack.is_empty() || roots != 1 {
                    return Err(malformed());
                }
                break;
            }
            _ => {
                if stack.is_empty() && matches!(event, Event::CData(_) | Event::GeneralRef(_)) {
                    return Err(malformed());
                }
                if let Some(t) = text_of(&event)? {
                    if let Some(frame) = stack.last_mut() {
                        frame.scalar = frame.scalar.saturating_add(t.len());
                        if frame.scalar > MAX_SCALAR {
                            return Err(limit());
                        }
                        if frame.name == "Tags" {
                            frame.separators +=
                                t.chars().filter(|c| matches!(c, ';' | ',' | '\t')).count();
                            if frame.separators > 10_000 {
                                return Err(limit());
                            }
                        }
                        if frame.header_hash {
                            frame.text.push_str(&t);
                        }
                    } else if !t.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n')) {
                        return Err(malformed());
                    }
                }
            }
        }
    }
    Ok(hash)
}
pub(crate) fn verify_header_hash(data: &[u8], expected: &[u8]) -> Result<(), ParseXmlError> {
    let found = validate(data)?.ok_or(ParseXmlError::HeaderHashMismatch)?;
    if found.as_slice() != expected {
        return Err(ParseXmlError::HeaderHashMismatch);
    }
    Ok(())
}
#[derive(Default)]
struct WipeWriter(Zeroizing<Vec<u8>>);
impl Write for WipeWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.0.len().saturating_add(bytes.len()) > MAX_NORMALIZED {
            return Err(crate::compression::resource_limit());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn emit(writer: &mut Writer<WipeWriter>, event: Event<'_>) -> Result<(), ParseXmlError> {
    writer.write_event(event).map_err(|e| {
        if e.kind() == std::io::ErrorKind::OutOfMemory {
            limit()
        } else {
            malformed()
        }
    })
}
/// All inner-stream bytes are consumed in source order before serde can reorder fields.
pub(super) fn normalize(
    data: &[u8],
    attachments: &[Value<Vec<u8>>],
    cipher: &mut dyn Cipher,
) -> Result<Zeroizing<Vec<u8>>, ParseXmlError> {
    validate(data)?;
    let xml = std::str::from_utf8(data).map_err(|_| malformed())?;
    let mut reader = Reader::from_str(xml);
    let mut writer = Writer::new(WipeWriter::default());
    let mut path: Vec<String> = Vec::new();
    let mut capture: Option<(BytesStart<'static>, u8, bool, bool, Zeroizing<String>)> = None;
    let mut attachment_count = attachments.len();
    let mut attachment_bytes: usize = attachments.iter().map(|a| a.len()).sum();
    if attachment_count > 10_000 || attachment_bytes > crate::compression::MAX_DECOMPRESSED {
        return Err(limit());
    }
    loop {
        let event = reader.read_event().map_err(|_| malformed())?;
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(s) | Event::Empty(s) => {
                let name = s.name().as_ref().to_owned();
                let kind = field_kind(&path, &name);
                if kind != 0 {
                    let (protected, compressed) = attrs(&s)?;
                    capture = Some((
                        s.into_owned(),
                        kind,
                        protected,
                        compressed,
                        Zeroizing::new(String::new()),
                    ));
                    if empty {
                        finish_capture(
                            capture.take().ok_or_else(malformed)?,
                            &mut writer,
                            cipher,
                            &mut attachment_count,
                            &mut attachment_bytes,
                        )?;
                    } else {
                        path.push(name);
                    }
                } else {
                    if empty {
                        emit(&mut writer, Event::Empty(s))?;
                    } else {
                        path.push(name);
                        emit(&mut writer, Event::Start(s))?;
                    }
                }
            }
            Event::End(e) => {
                path.pop();
                if let Some(c) = capture.take() {
                    finish_capture(
                        c,
                        &mut writer,
                        cipher,
                        &mut attachment_count,
                        &mut attachment_bytes,
                    )?;
                } else {
                    emit(&mut writer, Event::End(e))?;
                }
            }
            Event::Eof => break,
            e => {
                if let Some((_, _, _, _, text)) = capture.as_mut() {
                    if let Some(t) = text_of(&e)? {
                        text.push_str(&t);
                    }
                } else {
                    emit(&mut writer, e)?;
                }
            }
        }
    }
    Ok(writer.into_inner().0)
}
fn finish_capture(
    c: (BytesStart<'static>, u8, bool, bool, Zeroizing<String>),
    writer: &mut Writer<WipeWriter>,
    cipher: &mut dyn Cipher,
    count: &mut usize,
    bytes: &mut usize,
) -> Result<(), ParseXmlError> {
    let (start, kind, protected, compressed, text) = c;
    let mut result = if protected || kind == 3 {
        Zeroizing::new(STANDARD.decode(text.as_bytes()).map_err(|_| malformed())?)
    } else {
        Zeroizing::new(text.as_bytes().to_vec())
    };
    if protected {
        result = Zeroizing::new(cipher.decrypt(&result).map_err(|_| malformed())?);
    }
    if kind == 3 {
        if compressed && !result.is_empty() {
            result = Zeroizing::new(
                crate::compression::GZipCompression
                    .decompress(&result)
                    .map_err(|e| {
                        if e.kind() == std::io::ErrorKind::OutOfMemory {
                            limit()
                        } else {
                            malformed()
                        }
                    })?,
            );
        }
        *count += 1;
        *bytes = bytes.saturating_add(result.len());
        if *count > 10_000 || *bytes > crate::compression::MAX_DECOMPRESSED {
            return Err(limit());
        }
    } else if std::str::from_utf8(&result).is_err() {
        return Err(malformed());
    }
    let name = start.name().as_ref().to_owned();
    let mut out = BytesStart::new(name.as_str());
    for a in start.attributes() {
        let a = a.map_err(|_| malformed())?;
        if !matches!(a.key.as_ref(), "Protected" | "Compressed") {
            out.push_attribute(a);
        }
    }
    if kind != 2 {
        out.push_attribute((INTERNAL, "True"));
        out.push_attribute(("Protected", if protected { "True" } else { "False" }));
        if kind == 3 {
            out.push_attribute(("Compressed", "False"));
        }
    }
    emit(writer, Event::Start(out))?;
    let encoded = Zeroizing::new(STANDARD.encode(&*result));
    let key_encoded;
    let text = if kind == 2 {
        key_encoded = Zeroizing::new(format!("{KEY_PREFIX}{}", encoded.as_str()));
        key_encoded.as_str()
    } else {
        encoded.as_str()
    };
    emit(writer, Event::Text(BytesText::new(text)))?;
    emit(
        writer,
        Event::End(quick_xml::events::BytesEnd::new(name.as_str())),
    )?;
    Ok(())
}

#[cfg(test)]
mod import_tests {
    use super::*;
    const UUID: &str = "AQAAAAAAAAAAAAAAAAAAAA==";
    fn entry(content: &str) -> String {
        format!("<Entry><UUID>{UUID}</UUID>{content}</Entry>")
    }
    fn document(meta: &str, entries: &str) -> String {
        format!("<KeePassFile><Meta>{meta}</Meta><Root><Group><UUID>AAAAAAAAAAAAAAAAAAAAAA==</UUID><Name>Synthetic</Name>{entries}</Group></Root></KeePassFile>")
    }
    fn parse(xml: &str) -> Result<crate::db::Database, ParseXmlError> {
        let mut c = crate::config::InnerCipherConfig::Plain
            .get_cipher(&[])
            .unwrap();
        super::super::parse_xml(xml.as_bytes(), &[], &mut *c)
    }
    fn field(key: &str, value: &str, protected: bool) -> String {
        format!(
            "<String><Key>{key}</Key><Value Protected=\"{}\">{value}</Value></String>",
            if protected { "True" } else { "False" }
        )
    }
    #[test]
    fn import_preserves_string_whitespace_and_protects_plain_password() {
        let xml = document(
            "",
            &entry(&format!(
                "{}{}{}",
                field("Password", " &#9; secret &#10; ", false),
                field("  key  ", " &#32; ", false),
                field("Empty", "", false)
            )),
        );
        let db = parse(&xml).unwrap();
        let root = db.root();
        let e = root.entries().next().unwrap();
        assert_eq!(e.get_password(), Some(" \t secret \n "));
        assert!(e.fields.get("Password").unwrap().is_protected());
        assert_eq!(e.get("  key  "), Some("   "));
        assert_eq!(e.get("Empty"), Some(""));
    }
    #[test]
    fn import_consumes_history_live_and_late_meta_in_source_order() {
        let config = crate::config::InnerCipherConfig::Salsa20;
        let mut enc = config.get_cipher(b"synthetic-test-key").unwrap();
        // Stream encryption and decryption are the same operation; no save feature needed.
        let history = STANDARD.encode(enc.decrypt(b"old password").unwrap());
        let live = STANDARD.encode(enc.decrypt(b" live password ").unwrap());
        let binary = STANDARD.encode(enc.decrypt(b"synthetic attachment").unwrap());
        let body = entry(&format!(
            "<History>{}</History>{}",
            entry(&field("Password", &history, true)),
            field("Password", &live, true)
        ));
        let xml=format!("<KeePassFile><Root><Group><UUID>AAAAAAAAAAAAAAAAAAAAAA==</UUID><Name>Synthetic</Name>{body}</Group></Root><Meta><Binaries><Binary ID=\"0\" Protected=\"True\">{binary}</Binary></Binaries></Meta></KeePassFile>");
        let mut dec = config.get_cipher(b"synthetic-test-key").unwrap();
        let db = super::super::parse_xml(xml.as_bytes(), &[], &mut *dec).unwrap();
        let root = db.root();
        let e = root.entries().next().unwrap();
        assert_eq!(e.get_password(), Some(" live password "));
        assert_eq!(
            e.historical(0).unwrap().get_password(),
            Some("old password")
        );
        assert_eq!(
            db.attachments.values().next().unwrap().data.get(),
            b"synthetic attachment"
        );
    }
    #[test]
    fn import_rejects_ambiguous_fields_and_history() {
        for content in [
            format!(
                "{}{}",
                field("Password", "a", false),
                field("Password", "b", false)
            ),
            "<History><Entry><UUID>AgAAAAAAAAAAAAAAAAAAAA==</UUID></Entry></History>".into(),
            format!("<History>{}</History>", entry("<History/>")),
            "<String><Key>Password</Key><Value QuietKeyNormalized=\"True\">YQ==</Value></String>"
                .into(),
            "<Other Protected=\"True\">YQ==</Other>".into(),
            field("Password", "/w==", true),
        ] {
            assert!(
                parse(&document("", &entry(&content))).is_err(),
                "accepted invalid synthetic entry"
            );
        }
    }
    #[test]
    fn import_rejects_xml_declarations_namespaces_entities_and_trailing_roots() {
        let good = document("", "");
        for xml in [
            format!("{good}{good}"),
            format!("<?xml version=\"1.1\"?>{good}"),
            format!("<?xml version=\"1.0\" version=\"1.0\"?>{good}"),
            format!("<?xml version=\"1.0\" unsupported=\"yes\"?>{good}"),
            format!("<?xml version=\"1.0\" encoding=\"UTF-16\"?>{good}"),
            format!("<?evil run?>{good}"),
            format!("<!DOCTYPE KeePassFile []>{good}"),
            good.replace("<Meta>", "<Meta xmlns=\"urn:evil\">"),
            document("<Other>&unknown;</Other>", ""),
            document("<Other>&#x1;</Other>", ""),
            document("<Other><a:b/></Other>", ""),
        ] {
            assert!(parse(&xml).is_err());
        }
        let utf8 = b"<KeePassFile>\xff</KeePassFile>";
        assert!(validate(utf8).is_err());
    }
    #[test]
    fn import_xml_lexical_boundaries_and_bom() {
        let good = document("", &entry(&field("Password", "synthetic", false)));
        for xml in [
            format!("\u{feff}{good}"),
            format!(
                "\u{feff}{}",
                good.replace("<Meta></Meta>", "<Meta/>")
                    .replace("<Value Protected=\"False\">synthetic</Value>", "<Value/>")
            ),
            format!("\u{feff}<?xml version='1.0' encoding='UTF-8' standalone='yes'?>{good}"),
            format!("<!--before-->{good}<!--after-->"),
            format!(" \t\r\n{good} \n"),
        ] {
            assert!(parse(&xml).is_ok(), "legal XML boundary rejected");
        }
        for xml in [
            format!("<!--before--><?xml version='1.0'?>{good}"),
            format!(" <?xml version='1.0'?>{good}"),
            format!("\u{feff}\u{feff}{good}"),
            format!("<?xml version='1.0'?>\u{feff}{good}"),
            format!("{good}\u{feff}"),
            format!("<![CDATA[ ]]>{good}"),
            format!("{good}<![CDATA[]]>"),
            format!("&#32;{good}"),
            format!("{good}&#32;"),
            format!("\u{a0}{good}"),
            format!("{good}\u{a0}"),
            format!("<?xml version='1.0' standalone='garbage'?>{good}"),
            format!("<?xml version='1.0' encoding='UTF&#45;8'?>{good}"),
            format!("<?xml version='1.0' standalone='yes' encoding='UTF-8'?>{good}"),
            good.replace("synthetic", "a]]>b"),
            good.replace("<Meta>", "<Meta Other='a<b'>"),
        ] {
            assert!(parse(&xml).is_err(), "illegal XML boundary accepted");
        }
        let escaped = good.replace("synthetic", "]]&#62;");
        let parsed = parse(&escaped).unwrap();
        assert_eq!(
            parsed.root().entries().next().unwrap().get_password(),
            Some("]]>")
        );
    }
    #[test]
    fn import_scalar_depth_tag_and_object_budgets() {
        let cases = [
            document(
                &format!("<Other>{}</Other>", "x".repeat(MAX_SCALAR + 1)),
                "",
            ),
            document(&format!("{}{}", "<x>".repeat(65), "</x>".repeat(65)), ""),
            document("", &format!("<Tags>{}</Tags>", ";".repeat(10_001))),
            document("", &"<Entry/>".repeat(20_001)),
            document("", &"<Group/>".repeat(2_000)),
            document(
                &format!(
                    "<x {} />",
                    (0..33)
                        .map(|i| format!("a{i}=\"x\""))
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
                "",
            ),
        ];
        for xml in cases {
            assert!(matches!(
                validate(xml.as_bytes()),
                Err(ParseXmlError::ImportResourceLimit)
            ));
        }
    }
    #[test]
    fn import_cdata_and_entity_segments_preserve_whitespace() {
        let raw = " \t<![CDATA[ <&> ]]> &#x20;\r\n ";
        let db = parse(&document("", &entry(&field("Password", raw, false)))).unwrap();
        assert_eq!(
            db.root().entries().next().unwrap().get_password(),
            Some(" \t <&>   \n ")
        );
    }
    #[test]
    fn import_event_starttag_name_and_split_scalar_limits() {
        for xml in [
            document(&"<x/>".repeat(500_001), ""),
            document(&format!("<{} />", "a".repeat(257)), ""),
            document(&format!("<x a=\"{}\"/>", "a".repeat(256 * 1024)), ""),
            document(
                &format!("<x>{}<!-- split -->{}</x>", "a".repeat(MAX_SCALAR), "b"),
                "",
            ),
        ] {
            assert!(matches!(
                validate(xml.as_bytes()),
                Err(ParseXmlError::ImportResourceLimit)
            ));
        }
    }
    #[test]
    fn import_compressed_attachment_aggregate_limit_and_duplicate_ids() {
        let big = vec![0; 17 * 1024 * 1024];
        let mut g = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        g.write_all(&big).unwrap();
        let compressed = STANDARD.encode(g.finish().unwrap());
        let xml=document(&format!("<Binaries><Binary ID=\"0\" Compressed=\"True\">{compressed}</Binary><Binary ID=\"1\" Compressed=\"True\">{compressed}</Binary></Binaries>"),"");
        assert!(matches!(
            parse(&xml),
            Err(ParseXmlError::ImportResourceLimit)
        ));
        assert!(parse(&document(
            "<Binaries><Binary ID=\"0\"/><Binary ID=\"0\"/></Binaries>",
            ""
        ))
        .is_err());
    }
    #[test]
    fn import_header_hash_is_required_and_checked_without_cipher() {
        let expected = [7u8; 32];
        let xml = document(
            &format!("<HeaderHash>{}</HeaderHash>", STANDARD.encode(expected)),
            "",
        );
        assert!(verify_header_hash(xml.as_bytes(), &expected).is_ok());
        assert!(matches!(
            verify_header_hash(xml.as_bytes(), &[8; 32]),
            Err(ParseXmlError::HeaderHashMismatch)
        ));
        assert!(matches!(
            verify_header_hash(document("", "").as_bytes(), &expected),
            Err(ParseXmlError::HeaderHashMismatch)
        ));
        let dup = document(
            &format!(
                "<HeaderHash>{0}</HeaderHash><HeaderHash>{0}</HeaderHash>",
                STANDARD.encode(expected)
            ),
            "",
        );
        assert!(verify_header_hash(dup.as_bytes(), &expected).is_err());
    }
    #[test]
    fn import_attachment_count_and_aggregate_are_bounded() {
        let xml = document(
            &format!(
                "<Binaries>{}</Binaries>",
                (0..10_001)
                    .map(|i| format!("<Binary ID=\"{i}\"/>"))
                    .collect::<String>()
            ),
            "",
        );
        assert!(matches!(
            parse(&xml),
            Err(ParseXmlError::ImportResourceLimit)
        ));
        let mut cipher = crate::config::InnerCipherConfig::Plain
            .get_cipher(&[])
            .unwrap();
        let attachments = vec![Value::protected(vec![
            0u8;
            crate::compression::MAX_DECOMPRESSED
                + 1
        ])];
        assert!(matches!(
            normalize(document("", "").as_bytes(), &attachments, &mut *cipher),
            Err(ParseXmlError::ImportResourceLimit)
        ));
    }
}
