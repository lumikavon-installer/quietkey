use super::*;

fn csv(input: &str) -> Result<ParsedImport, ImportError> {
    parse_import(input.as_bytes(), ImportFormat::Csv, None, None)
}
fn xml(input: &str) -> Result<ParsedImport, ImportError> {
    parse_import(input.as_bytes(), ImportFormat::Xml, None, None)
}
fn field(key: &str, value: &str) -> String {
    format!("<String><Key>{key}</Key><Value>{value}</Value></String>")
}
fn document(body: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><KeePassFile><Meta/><Root><Group><Name>Fictional</Name>{body}</Group></Root></KeePassFile>")
}
fn entry(body: &str) -> String {
    format!("<Entry>{body}</Entry>")
}
fn basic_xml() -> String {
    document(&entry(
        &(field("Title", "Demo") + &field("Password", "fictional-only")),
    ))
}

#[test]
fn csv_aliases_and_fictional_plaintext_password() {
    let p = csv("Account,Login Name,Password,Web Site,Comments\r\nExample,alex,fictional-only,https://example.invalid,hello\r\n").unwrap();
    assert_eq!(p.total, 1);
    assert_eq!(p.entries.len(), 1);
    let e = &p.entries[0];
    assert_eq!(e.title, "Example");
    assert_eq!(e.username, "alex");
    assert_eq!(&*e.password, "fictional-only");
    assert_eq!(e.url, "https://example.invalid");
    assert_eq!(e.notes, "hello");
    assert!(!format!("{p:?}").contains("fictional-only"));
    assert_eq!(p.suggested_mapping.unwrap().password, Some(2));
}
#[test]
fn csv_quotes_multiline_bom_empty_and_unicode() {
    let p = csv("\u{feff}Title,Password,Notes,Group\r\n\"A, B\",\"  fictional\"\"secret  \",\"line1\r\nline2\",\"家庭/测试\"\r\n,, ,\r\n").unwrap();
    assert_eq!(p.total, 1);
    assert_eq!(&*p.entries[0].password, "  fictional\"secret  ");
    assert_eq!(p.entries[0].notes, "line1\r\nline2");
    assert_eq!(p.entries[0].group_path, ["家庭", "测试"]);
    assert_eq!(p.groups.len(), 2);
}
#[test]
fn csv_mapping_is_positional_and_no_guess_when_unknown() {
    let p = csv("Mystery,Other\nfictional-secret,Example\n").unwrap();
    assert_eq!(p.total, 1);
    assert!(p.entries.is_empty());
    assert_eq!(p.suggested_mapping.unwrap().title, None);
    let mapping = CsvMapping {
        title: Some(1),
        password: Some(0),
        ..Default::default()
    };
    let p = parse_import(
        b"Mystery,Other\nfictional-secret,Example\n",
        ImportFormat::Csv,
        None,
        Some(&mapping),
    )
    .unwrap();
    assert_eq!(p.entries[0].title, "Example");
    assert_eq!(&*p.entries[0].password, "fictional-secret");
}
#[test]
fn csv_every_known_password_alias_is_hidden_from_visible_mapping() {
    for alias in [
        "Password",
        "Login_Password",
        "Passphrase",
        "密码",
        "passwd",
        "口令",
    ] {
        let text = format!("Title,{alias},Other\nDemo,fictional-secret,another\n");
        for visible in 0..6 {
            let mut m = CsvMapping {
                password: Some(2),
                ..Default::default()
            };
            match visible {
                0 => m.title = Some(1),
                1 => m.username = Some(1),
                2 => m.url = Some(1),
                3 => m.notes = Some(1),
                4 => m.group = Some(1),
                _ => m.expires_at = Some(1),
            };
            assert_eq!(
                parse_import(text.as_bytes(), ImportFormat::Csv, None, Some(&m)).unwrap_err(),
                ImportError::InvalidMapping
            );
        }
    }
}
#[test]
fn csv_bad_mapping_headers_and_quotes_are_rejected() {
    for text in ["Title,title\na,b", "Title,Title_\na,b", "Title,\na,b"] {
        assert_eq!(csv(text).unwrap_err(), ImportError::InvalidCsvHeaders);
    }
    for text in [
        "Title,Notes\na,b\"c",
        "Title\n\"unclosed",
        "Title\n\"closed\"x",
        "Title\n\"closed\" ",
    ] {
        assert_eq!(csv(text).unwrap_err(), ImportError::MalformedCsv);
    }
    for m in [
        CsvMapping {
            title: Some(8),
            ..Default::default()
        },
        CsvMapping {
            title: Some(0),
            password: Some(0),
            ..Default::default()
        },
    ] {
        assert_eq!(
            parse_import(b"Title\nDemo", ImportFormat::Csv, None, Some(&m)).unwrap_err(),
            ImportError::InvalidMapping
        );
    }
    assert_eq!(
        parse_import(b"Title\n\xff", ImportFormat::Csv, None, None).unwrap_err(),
        ImportError::MalformedCsv
    );
}
#[test]
fn csv_invalid_rows_do_not_leak_content_and_preserve_total() {
    let p = csv("Title,Password,ExpiresAt\nGood,fictional-secret,2024-01-01\nBad,fictional-secret,not-a-time\n,fictional-secret,never\nTooFew\n").unwrap();
    assert_eq!(p.total, 4);
    assert_eq!(p.entries.len(), 1);
    assert_eq!(p.issues.len(), 3);
    assert_eq!(p.entries[0].expires_at, Some(1_704_067_200_000));
    assert!(!format!("{:?}", p.issues).contains("fictional-secret"));
}
#[test]
fn csv_record_column_field_and_path_limits() {
    let too_many = format!(
        "{}\n",
        (0..129)
            .map(|n| format!("c{n}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    assert_eq!(csv(&too_many).unwrap_err(), ImportError::ResourceLimit);
    let long = format!("Title,Notes\nDemo,{}", "a".repeat(MAX_FIELD_BYTES + 1));
    assert_eq!(csv(&long).unwrap_err(), ImportError::ResourceLimit);
    let long = format!("Title,Password\nDemo,{}", "a".repeat(4097));
    assert!(csv(&long).unwrap().entries.is_empty());
    let deep = format!(
        "Title,Group\nDemo,{}",
        vec!["g"; MAX_GROUP_DEPTH + 1].join("/")
    );
    assert_eq!(csv(&deep).unwrap_err(), ImportError::ResourceLimit);
    let mut records = "Title\n".to_owned();
    records.push_str(&"Demo\n".repeat(MAX_ENTRIES + 1));
    assert_eq!(csv(&records).unwrap_err(), ImportError::ResourceLimit);
}
#[test]
fn xml_nested_groups_are_not_flattened_and_history_is_not_imported() {
    let current = field("Title", "Current")
        + &field("Password", "fictional-live")
        + &format!(
            "<History>{}</History>",
            entry(&(field("Title", "Old") + &field("Password", "fictional-old")))
        );
    let doc = document(&format!(
        "<Group><Name>Work/Team</Name>{}<Group><Name>Nested</Name>{}</Group></Group>",
        entry(&current),
        entry(&field("Title", "Deep"))
    ));
    let p = xml(&doc).unwrap();
    assert_eq!(p.total, 2);
    assert_eq!(p.entries.len(), 2);
    assert_eq!(p.entries[0].title, "Current");
    assert_eq!(&*p.entries[0].password, "fictional-live");
    assert_eq!(
        p.entries[1].group_path,
        ["Fictional", "Work/Team", "Nested"]
    );
    assert_eq!(p.groups.len(), 3);
    assert_eq!(p.issues.len(), 1);
}
#[test]
fn xml_plaintext_memory_protection_is_distinct_from_ciphertext() {
    let plain = document(&entry(&(field("Title","Demo")+"<String><Key>Password</Key><Value ProtectInMemory=\"True\">  fictional &amp; secret  </Value></String>")));
    assert_eq!(
        &*xml(&plain).unwrap().entries[0].password,
        "  fictional & secret  "
    );
    for attribute in [
        "Protected=\"True\"",
        "Protected=\"true\"",
        "Protected=\"1\"",
        "Protected=\"&#84;rue\"",
    ] {
        let doc = basic_xml().replace(
            "<Value>fictional-only",
            &format!("<Value {attribute}>fictional-only"),
        );
        assert_eq!(xml(&doc).unwrap_err(), ImportError::ProtectedXml);
    }
    let history = document(&entry(&(field("Title","Demo")+"<History><Entry><String><Key>Password</Key><Value Protected=\"True\">AAAA</Value></String></Entry></History>")));
    assert_eq!(xml(&history).unwrap_err(), ImportError::ProtectedXml);
}
#[test]
fn xml_entities_cdata_whitespace_and_expiry_are_preserved() {
    let doc = document(&entry(&(field("Title","Demo")+"<String><Key>Password</Key><Value> &#x41;<![CDATA[ & raw\r\n]]>&lt; </Value></String><Times><Expires>True</Expires><ExpiryTime>2024-01-01T01:00:00+01:00</ExpiryTime></Times>")));
    let p = xml(&doc).unwrap();
    assert_eq!(&*p.entries[0].password, " A & raw\n< ");
    assert_eq!(p.entries[0].expires_at, Some(1_704_067_200_000));
}
#[test]
fn xml_dtd_namespaces_declarations_and_external_content_are_rejected() {
    for doc in ["<!DOCTYPE KeePassFile [<!ENTITY x SYSTEM 'file:///fictional'>]><KeePassFile><Root/></KeePassFile>",
      "<?xml-stylesheet href='https://example.invalid'?><KeePassFile><Root/></KeePassFile>",
      "<KeePassFile xmlns='urn:fictional'><Root/></KeePassFile>",
      "<x:KeePassFile><Root/></x:KeePassFile>"] {
        assert_eq!(xml(doc).unwrap_err(),ImportError::UnsupportedXml);
    }
    for doc in [
        "<?xml version='1.1'?><KeePassFile><Root/></KeePassFile>",
        "<?xml version='1.0' encoding='UTF-16'?><KeePassFile><Root/></KeePassFile>",
        "<KeePassFile><Root/></KeePassFile><KeePassFile><Root/></KeePassFile>",
        "<KeePassFile><Root/></KeePassFile>unexpected",
        "<KeePassFile><Root/></oops>",
    ] {
        assert!(xml(doc).is_err());
    }
    assert!(xml(&basic_xml().replace("fictional-only", "&external;")).is_err());
    assert!(xml(&basic_xml().replace("fictional-only", "&#0;")).is_err());
}
#[test]
fn xml_duplicate_fields_and_ambiguous_structure_are_rejected() {
    for body in [
        entry(&(field("Title", "One") + &field("Title", "Two"))),
        entry("<String><Key>Title</Key><Key>Other</Key><Value>Demo</Value></String>"),
        entry("<String><Key>Title</Key><Value>Demo</Value><Value>Other</Value></String>"),
        entry("<String><Key>Title</Key></String>"),
        entry("<String><Key>Title</Key><Value><Other>Demo</Other></Value></String>"),
        "<Wrapper><Entry/></Wrapper>".into(),
        "<Group><Entry/><Name>Late</Name></Group>".into(),
        "<Group><Name>One</Name><Name>Two</Name></Group>".into(),
        entry("<History><Entry><History/></Entry></History>"),
        entry("<Times/><Times/>"),
    ] {
        assert_eq!(
            xml(&document(&body)).unwrap_err(),
            ImportError::MalformedXml,
            "{body}"
        );
    }
}
#[test]
fn xml_empty_values_groups_and_invalid_expiry_are_consistent() {
    let p = xml(&document(&format!(
        "<Group><Name>Empty</Name></Group>{}",
        entry(&(field("Title", "Demo") + "<String><Key>Password</Key><Value/></String>"))
    )))
    .unwrap();
    assert_eq!(p.entries.len(), 1);
    assert!(p.entries[0].password.is_empty());
    assert_eq!(p.groups.len(), 2);
    let p = xml(&document(&entry(
        &(field("Title", "Demo") + "<Times><Expires>True</Expires></Times>"),
    )))
    .unwrap();
    assert_eq!(p.total, 1);
    assert!(p.entries.is_empty());
    assert_eq!(p.issues.len(), 1);
}
#[test]
fn xml_resource_limits_are_checked_without_recursion() {
    let deep = format!(
        "<KeePassFile><Root>{}{}</Root></KeePassFile>",
        "<Wrapper>".repeat(MAX_XML_DEPTH),
        "</Wrapper>".repeat(MAX_XML_DEPTH)
    );
    assert_eq!(xml(&deep).unwrap_err(), ImportError::ResourceLimit);
    let large = basic_xml().replace("fictional-only", &"a".repeat(MAX_FIELD_BYTES + 1));
    assert_eq!(xml(&large).unwrap_err(), ImportError::ResourceLimit);
    let large_tag = format!(
        "<KeePassFile {}><Root/></KeePassFile>",
        (0..33)
            .map(|n| format!("a{n}='v'"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    assert_eq!(xml(&large_tag).unwrap_err(), ImportError::ResourceLimit);
    let groups = document(&"<Group><Name>same</Name></Group>".repeat(MAX_GROUPS));
    assert_eq!(xml(&groups).unwrap_err(), ImportError::ResourceLimit);
}
#[test]
fn duplicate_keys_are_normalized_without_changing_url_path_case() {
    let key = normalized_duplicate_key(" Demo ", " ALEX ", " HTTPS://EXAMPLE.invalid/ ");
    assert_eq!(
        key,
        normalized_duplicate_key("demo", "alex", "https://example.invalid")
    );
    assert_ne!(
        normalized_duplicate_key("demo", "alex", "https://example.invalid/A"),
        normalized_duplicate_key("demo", "alex", "https://example.invalid/a")
    );
    assert_ne!(
        normalized_duplicate_key("a|b", "c", "d"),
        normalized_duplicate_key("a", "b|c", "d")
    );
}

fn dict_entry(out: &mut Vec<u8>, kind: u8, key: &str, value: &[u8]) {
    out.push(kind);
    out.extend_from_slice(&(key.len() as u32).to_le_bytes());
    out.extend_from_slice(key.as_bytes());
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value);
}
fn argon_dict(memory: u64, iterations: u64, lanes: u32, version: u32) -> Vec<u8> {
    let mut out = vec![0, 1];
    dict_entry(
        &mut out,
        0x42,
        "$UUID",
        &[
            0x9e, 0x29, 0x8b, 0x19, 0x56, 0xdb, 0x47, 0x73, 0xb2, 0x3d, 0xfc, 0x3e, 0xc6, 0xf0,
            0xa1, 0xe6,
        ],
    );
    dict_entry(&mut out, 0x42, "S", &[1; 32]);
    dict_entry(&mut out, 0x05, "M", &memory.to_le_bytes());
    dict_entry(&mut out, 0x05, "I", &iterations.to_le_bytes());
    dict_entry(&mut out, 0x04, "P", &lanes.to_le_bytes());
    dict_entry(&mut out, 0x04, "V", &version.to_le_bytes());
    out.push(0);
    out
}
fn aes_dict(rounds: u64) -> Vec<u8> {
    let mut out = vec![0, 1];
    dict_entry(
        &mut out,
        0x42,
        "$UUID",
        &[
            0xc9, 0xd9, 0xf3, 0x9a, 0x62, 0x8a, 0x44, 0x60, 0xbf, 0x74, 0x0d, 0x08, 0xc1, 0x8a,
            0x4f, 0xea,
        ],
    );
    dict_entry(&mut out, 0x42, "S", &[1; 32]);
    dict_entry(&mut out, 0x05, "R", &rounds.to_le_bytes());
    out.push(0);
    out
}
#[test]
fn argon_bytes_to_kib_versions_bounds_and_work_budget() {
    for version in [0x10, 0x13] {
        assert!(kdbx::preflight_kdf(&argon_dict(1024 * 1024, 50, 1, version)).is_ok());
        assert!(kdbx::preflight_kdf(&argon_dict(256 * 1024 * 1024, 4, 16, version)).is_ok());
    }
    for (memory, iterations, lanes) in [
        (u64::MAX, 1, 1),
        (1024 * 1024, u64::MAX, 1),
        (256 * 1024 * 1024 + 1, 1, 1),
        (1024 * 1024, 101, 1),
        (1024 * 1024, 1, 17),
        (256 * 1024 * 1024, 5, 1),
    ] {
        assert_eq!(
            kdbx::preflight_kdf(&argon_dict(memory, iterations, lanes, 0x13)).unwrap_err(),
            ImportError::KdfResourceLimit
        );
    }
    for (memory, iterations, lanes) in [(8191, 1, 1), (8192, 0, 1), (8192, 1, 0), (8192, 1, 2)] {
        assert_eq!(
            kdbx::preflight_kdf(&argon_dict(memory, iterations, lanes, 0x13)).unwrap_err(),
            ImportError::MalformedKdbx
        );
    }
    assert_eq!(
        kdbx::preflight_kdf(&argon_dict(8192, 1, 1, 0x14)).unwrap_err(),
        ImportError::UnsupportedKdf
    );
}
#[test]
fn aes_rounds_and_variant_dictionary_are_bounded() {
    assert!(kdbx::preflight_kdf(&aes_dict(10_000_000)).is_ok());
    assert_eq!(
        kdbx::preflight_kdf(&aes_dict(10_000_001)).unwrap_err(),
        ImportError::KdfResourceLimit
    );
    let mut extra = argon_dict(8192, 1, 1, 0x13);
    extra.pop();
    dict_entry(&mut extra, 0x42, "K", &[0]);
    extra.push(0);
    assert_eq!(
        kdbx::preflight_kdf(&extra).unwrap_err(),
        ImportError::UnsupportedKdf
    );
    let mut duplicate = argon_dict(8192, 1, 1, 0x13);
    duplicate.pop();
    dict_entry(&mut duplicate, 0x04, "P", &1u32.to_le_bytes());
    duplicate.push(0);
    assert_eq!(
        kdbx::preflight_kdf(&duplicate).unwrap_err(),
        ImportError::MalformedKdbx
    );
    for length in 0..argon_dict(8192, 1, 1, 0x13).len() {
        assert!(kdbx::preflight_kdf(&argon_dict(8192, 1, 1, 0x13)[..length]).is_err());
    }
}
const KDBX3: &[u8] = include_bytes!("../../tests/imports/fixtures/test_db_with_password.kdbx");
const KDBX4: &[u8] =
    include_bytes!("../../tests/imports/fixtures/test_db_kdbx4_with_password_argon2id.kdbx");
const KDBX41: &[u8] =
    include_bytes!("../../tests/imports/fixtures/test_db_kdbx41_with_password_aes.kdbx");
#[test]
fn official_public_fictional_kdbx_31_40_41_read_and_authentication() {
    for bytes in [KDBX3, KDBX4, KDBX41] {
        assert!(kdbx::preflight(bytes).is_ok());
        let p = parse_import(bytes, ImportFormat::Kdbx, Some("demopass"), None).unwrap();
        assert!(!p.entries.is_empty());
        assert!(!p.groups.is_empty());
        assert_eq!(
            parse_import(bytes, ImportFormat::Kdbx, None, None).unwrap_err(),
            ImportError::PasswordRequired
        );
        assert_eq!(
            parse_import(bytes, ImportFormat::Kdbx, Some("fictional-wrong"), None).unwrap_err(),
            ImportError::AuthenticationFailed
        );
    }
}
#[test]
fn kdbx_versions_header_lengths_and_truncations_fail_before_kdf() {
    for (major, minor) in [(2u16, 0u16), (3, 0), (3, 2), (4, 2), (5, 0)] {
        let mut data = KDBX4.to_vec();
        data[8..10].copy_from_slice(&minor.to_le_bytes());
        data[10..12].copy_from_slice(&major.to_le_bytes());
        assert_eq!(
            kdbx::preflight(&data).unwrap_err(),
            ImportError::UnsupportedKdbx
        );
    }
    for length in 0..128 {
        assert!(kdbx::preflight(&KDBX4[..length]).is_err());
    }
    let mut data = KDBX4.to_vec();
    data[13..17].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        kdbx::preflight(&data).unwrap_err(),
        ImportError::ResourceLimit
    );
}
#[test]
fn deterministic_small_adversarial_inputs_do_not_panic() {
    let mut state = 0x4d595df4d0f33173u64;
    for length in 1..512 {
        let mut bytes = vec![0; length];
        for b in &mut bytes {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *b = state as u8;
        }
        for format in [ImportFormat::Csv, ImportFormat::Xml, ImportFormat::Kdbx] {
            let _ = parse_import(&bytes, format, None, None);
        }
    }
}

#[test]
fn generated_kdbx41_kdf_cipher_compression_and_inner_stream_matrix() {
    use keepass::{
        config::{
            CompressionConfig, InnerCipherConfig, KdfConfig, OuterCipherConfig, VariantDictionary,
        },
        Database, DatabaseKey,
    };
    let mut kdfs = vec![KdfConfig::Aes { rounds: 10 }];
    for uuid in [
        vec![
            0xef, 0x63, 0x6d, 0xdf, 0x8c, 0x29, 0x44, 0x4b, 0x91, 0xf7, 0xa9, 0xa4, 0x03, 0xe3,
            0x0a, 0x0c,
        ],
        vec![
            0x9e, 0x29, 0x8b, 0x19, 0x56, 0xdb, 0x47, 0x73, 0xb2, 0x3d, 0xfc, 0x3e, 0xc6, 0xf0,
            0xa1, 0xe6,
        ],
    ] {
        for version in [0x10u32, 0x13] {
            let mut dict = VariantDictionary::new();
            dict.set("$UUID", uuid.clone());
            dict.set("S", vec![7u8; 32]);
            dict.set("M", 8192u64);
            dict.set("I", 2u64);
            dict.set("P", 1u32);
            dict.set("V", version);
            let (config, _): (KdfConfig, Vec<u8>) = dict.try_into().unwrap();
            kdfs.push(config);
        }
    }
    let mut cases = 0;
    for kdf in kdfs {
        for outer in [OuterCipherConfig::AES256, OuterCipherConfig::ChaCha20] {
            for compression in [CompressionConfig::None, CompressionConfig::GZip] {
                for inner in [
                    InnerCipherConfig::Plain,
                    InnerCipherConfig::Salsa20,
                    InnerCipherConfig::ChaCha20,
                ] {
                    let mut db = Database::new();
                    db.config.kdf_config = kdf.clone();
                    db.config.outer_cipher_config = outer.clone();
                    db.config.compression_config = compression.clone();
                    db.config.inner_cipher_config = inner;
                    db.root_mut().name = "Root".into();
                    let mut root = db.root_mut();
                    let mut group = root.add_group();
                    group.name = "Team/WithSlash".into();
                    let mut e = group.add_entry();
                    e.set_unprotected("Title", "Demo");
                    e.set_unprotected("UserName", "alex");
                    e.set_protected("Password", "  fictional & <password>\n  ");
                    e.set_unprotected("Notes", "  multiline\nnotes  ");
                    e.times.expires = Some(true);
                    e.times.expiry = Some(
                        chrono::DateTime::from_timestamp(1_704_067_200, 0)
                            .unwrap()
                            .naive_utc(),
                    );
                    let mut bytes = Vec::new();
                    db.save(
                        &mut bytes,
                        DatabaseKey::new().with_password("fictional-master"),
                    )
                    .unwrap();
                    let p =
                        parse_import(&bytes, ImportFormat::Kdbx, Some("fictional-master"), None)
                            .unwrap();
                    assert_eq!(p.entries.len(), 1);
                    let e = &p.entries[0];
                    assert_eq!(e.group_path, ["Root", "Team/WithSlash"]);
                    assert_eq!(&*e.password, "  fictional & <password>\n  ");
                    assert_eq!(e.notes, "  multiline\nnotes  ");
                    assert_eq!(e.expires_at, Some(1_704_067_200_000));
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 60);
}

#[test]
fn import_file_bound_and_errors_do_not_include_input_or_password() {
    for format in [ImportFormat::Csv, ImportFormat::Xml, ImportFormat::Kdbx] {
        assert_eq!(
            parse_import(&[], format, None, None).unwrap_err(),
            ImportError::Empty
        );
        assert_eq!(
            parse_import(&vec![0; MAX_IMPORT_BYTES + 1], format, None, None).unwrap_err(),
            ImportError::ResourceLimit
        );
    }
    let error = parse_import(
        KDBX4,
        ImportFormat::Kdbx,
        Some("fictional-sensitive-master"),
        None,
    )
    .unwrap_err();
    assert!(!error.to_string().contains("fictional-sensitive-master"));
    assert_eq!(error.code(), "IMPORT_AUTH");
}

#[test]
fn xml_rejects_invalid_comments_names_attributes_and_split_scalars() {
    for doc in [
        document("<!-- invalid -- comment -->"),
        document("<1invalid/>"),
        document("<Other 1invalid='x'/>"),
        document("<Other attr='&#0;'/>"),
        document("<!--\u{1}-->"),
    ] {
        assert!(xml(&doc).is_err());
    }
    let doc = document(&format!("<!--{}-->", "x".repeat(MAX_FIELD_BYTES + 1)));
    assert_eq!(xml(&doc).unwrap_err(), ImportError::ResourceLimit);
    let doc = basic_xml().replace(
        "fictional-only",
        &format!("{}<!--split-->{}", "a".repeat(MAX_FIELD_BYTES), "b"),
    );
    assert_eq!(xml(&doc).unwrap_err(), ImportError::ResourceLimit);
    let repeated = format!("<History>{}</History>", "<Entry/>".repeat(20_000));
    assert_eq!(
        xml(&document(&entry(&(field("Title", "Demo") + &repeated)))).unwrap_err(),
        ImportError::ResourceLimit
    );
}

fn replace_outer_field(source: &[u8], target: u8, new: &[u8]) -> Vec<u8> {
    assert_eq!(&source[10..12], &4u16.to_le_bytes());
    let mut pos = 12;
    loop {
        let kind = source[pos];
        let len = u32::from_le_bytes(source[pos + 1..pos + 5].try_into().unwrap()) as usize;
        if kind == target {
            let mut out = source[..pos + 1].to_vec();
            out.extend_from_slice(&(new.len() as u32).to_le_bytes());
            out.extend_from_slice(new);
            out.extend_from_slice(&source[pos + 5 + len..]);
            return out;
        }
        assert_ne!(kind, 0);
        pos += 5 + len;
    }
}
#[test]
fn kdbx_fixed_width_header_fields_and_expensive_kdf_are_preflighted() {
    for kind in [2, 3, 4, 7] {
        for len in [0, 1, 2, 3, 5, 17, 31, 33] {
            let modified = replace_outer_field(KDBX4, kind, &vec![0; len]);
            assert!(kdbx::preflight(&modified).is_err());
        }
    }
    let modified = replace_outer_field(KDBX4, 11, &argon_dict(u64::MAX, 1, 1, 0x13));
    assert_eq!(
        parse_import(&modified, ImportFormat::Kdbx, None, None).unwrap_err(),
        ImportError::KdfResourceLimit
    );
    let modified = replace_outer_field(KDBX4, 11, &argon_dict(8192, 1, 1, 0x14));
    assert_eq!(
        parse_import(&modified, ImportFormat::Kdbx, None, None).unwrap_err(),
        ImportError::UnsupportedKdf
    );
    let modified = replace_outer_field(KDBX4, 3, &2u32.to_le_bytes());
    assert_eq!(
        kdbx::preflight(&modified).unwrap_err(),
        ImportError::UnsupportedKdbx
    );
    let mut modified = KDBX4.to_vec();
    modified.splice(12..12, [3, 4, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        kdbx::preflight(&modified).unwrap_err(),
        ImportError::MalformedKdbx
    );
}
#[test]
fn csv_skipped_custom_columns_and_explicit_mapping_are_reported() {
    let p = csv("Title,Password,TOTP,Created\nDemo,fictional,fictional-totp,2024-01-01\n").unwrap();
    assert_eq!(p.entries.len(), 1);
    assert_eq!(p.issues.len(), 1);
    assert!(p.issues[0].message.contains("Unmapped CSV"));
    assert!(!p.issues[0].message.contains("fictional-totp"));
    let p = csv("Title,Password,TOTP\nDemo,fictional,\n").unwrap();
    assert!(p.issues.is_empty());
}

#[test]
fn independent_kdbx_aes_argond_and_chacha20_files_import() {
    let cases: &[(&[u8], usize, usize)] = &[
        (
            include_bytes!("../../tests/imports/fixtures/test_db_kdbx4_with_password_aes.kdbx"),
            1,
            1,
        ),
        (
            include_bytes!("../../tests/imports/fixtures/test_db_kdbx4_with_password_argon2.kdbx"),
            2,
            1,
        ),
        (
            include_bytes!(
                "../../tests/imports/fixtures/test_db_kdbx4_with_password_argon2_chacha20.kdbx"
            ),
            1,
            1,
        ),
        (
            include_bytes!(
                "../../tests/imports/fixtures/test_db_kdbx4_with_password_argon2id_chacha20.kdbx"
            ),
            1,
            1,
        ),
    ];
    for (bytes, count, valid) in cases {
        let p = parse_import(bytes, ImportFormat::Kdbx, Some("demopass"), None).unwrap();
        assert_eq!(p.total, *count);
        assert_eq!(
            p.entries.len(),
            *valid,
            "total={}, issues={:?}, titles={:?}",
            p.total,
            p.issues,
            p.entries.iter().map(|e| &e.title).collect::<Vec<_>>()
        );
    }
    assert_eq!(
        parse_import(KDBX3, ImportFormat::Kdbx, Some("demopass"), None)
            .unwrap()
            .total,
        6
    );
}
#[test]
fn real_public_keyfile_fixture_and_twofish_are_explicitly_unsupported() {
    let keyfile = include_bytes!("../../tests/imports/fixtures/test_db_kdbx4_with_keyfile.kdbx");
    assert!(kdbx::preflight(keyfile).is_ok());
    for password in ["", "demopass"] {
        let error = parse_import(keyfile, ImportFormat::Kdbx, Some(password), None).unwrap_err();
        assert_eq!(error, ImportError::AuthenticationFailed);
        assert!(error.to_string().contains("Key-file"));
    }
    let twofish = include_bytes!(
        "../../tests/imports/fixtures/test_db_kdbx4_with_password_argon2_twofish.kdbx"
    );
    assert_eq!(
        parse_import(twofish, ImportFormat::Kdbx, None, None).unwrap_err(),
        ImportError::UnsupportedKdbx
    );
}

#[test]
fn xml_declarations_are_strict_and_literal_cdata_terminators_rejected() {
    let body = basic_xml();
    let body = body.split_once("?>").unwrap().1;
    for declaration in [
        "<?xml version='1.0' version='1.1'?>",
        "<?xml version='1.0' standalone='garbage'?>",
        "<?xml version='1.0' arbitrary='value'?>",
        "<?xml version='1.0' standalone='yes' encoding='UTF-8'?>",
        "<?xml version='1.0' encoding='UTF-8' encoding='UTF-8'?>",
        " <?xml version='1.0'?>",
        "<!--before--><?xml version='1.0'?>",
    ] {
        assert_eq!(
            xml(&format!("{declaration}{body}")).unwrap_err(),
            ImportError::MalformedXml
        );
    }
    for declaration in [
        "<?xml version='1.0'?>",
        "<?xml version='1.0' standalone='yes'?>",
        "<?xml version='1.0' encoding='utf-8' standalone='no'?>",
    ] {
        assert_eq!(
            xml(&format!("{declaration}{body}")).unwrap().entries.len(),
            1
        );
    }
    assert_eq!(
        xml(&basic_xml().replace("fictional-only", "a]]>b")).unwrap_err(),
        ImportError::MalformedXml
    );
    assert_eq!(
        &*xml(&basic_xml().replace("fictional-only", "a]]&gt;b"))
            .unwrap()
            .entries[0]
            .password,
        "a]]>b"
    );
    assert_eq!(
        xml(&basic_xml().replace("<Value>fictional-only", "<Value attr='<'>fictional-only"))
            .unwrap_err(),
        ImportError::MalformedXml
    );
}

#[test]
fn xml_bom_and_outside_root_lexical_boundaries() {
    let good = basic_xml();
    assert_eq!(xml(&format!("\u{feff}{good}")).unwrap().entries.len(), 1);
    assert!(xml(&format!("\u{feff}\u{feff}{good}")).is_err());
    let without_decl = good.split_once("?>").unwrap().1;
    assert_eq!(
        xml(&format!(" \r\n<!--ok-->{without_decl}<!--ok-->\t"))
            .unwrap()
            .entries
            .len(),
        1
    );
    for prefix in ["\u{a0}", "&#32;", "<![CDATA[ ]]>"] {
        assert!(xml(&format!("{prefix}{without_decl}")).is_err());
        assert!(xml(&format!("{without_decl}{prefix}")).is_err());
    }
}

#[test]
fn structured_mutation_corpus_stays_bounded_and_panic_free() {
    let xml_source = basic_xml().into_bytes();
    let csv_source =
        b"Title,Username,Password,Notes\nDemo,alex,fictional,\"line one\nline two\"\n".to_vec();
    for (source, format) in [
        (xml_source, ImportFormat::Xml),
        (csv_source, ImportFormat::Csv),
    ] {
        for position in 0..source.len() {
            for replacement in [0, b'<', b'>', b'\"', b'\'', b'/', b',', b'\n', 0xff] {
                let mut mutated = source.clone();
                mutated[position] = replacement;
                let result = parse_import(&mutated, format, None, None);
                if let Ok(parsed) = result {
                    assert!(parsed.entries.len() <= parsed.total);
                    assert!(parsed.total <= MAX_ENTRIES);
                }
            }
            let mut deleted = source.clone();
            deleted.remove(position);
            let _ = parse_import(&deleted, format, None, None);
        }
    }
    // Header mutations use preflight only: this deliberately cannot trigger KDF work.
    for position in 0..KDBX4.len().min(256) {
        for replacement in [0, 0xff, b'$', 0x42] {
            let mut mutated = KDBX4.to_vec();
            mutated[position] = replacement;
            let _ = kdbx::preflight(&mutated);
        }
    }
}
