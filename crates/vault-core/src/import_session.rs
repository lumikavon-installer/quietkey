//! Transactional import staging. Only validated rows enter duplicate counts.
use crate::{
    engine::{Ticket, VaultEngine},
    error::{Result, VaultError},
    import::{self, CsvMapping, ImportIssue, ParsedImport},
    model::*,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    time::{Duration, Instant},
};
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub token: String,
    pub total: usize,
    pub valid: usize,
    pub duplicates: usize,
    pub group_count: usize,
    pub valid_groups: usize,
    pub new_groups: usize,
    pub headers: Vec<String>,
    pub suggested_mapping: Option<CsvMapping>,
    pub issues: Vec<ImportIssue>,
    pub samples: Vec<ImportSample>,
}
#[derive(Serialize, Clone)]
pub struct ImportSample {
    pub title: String,
    pub username: String,
    pub duplicate: bool,
}
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum DuplicatePolicy {
    Skip,
    KeepBoth,
    Overwrite,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCommit {
    pub snapshot: Snapshot,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub groups_added: usize,
}
struct PendingEntry {
    entry: Entry,
    group_name: Option<String>,
}
pub(crate) struct StagedImport {
    token: String,
    ticket: Ticket,
    created: Instant,
    entries: Vec<PendingEntry>,
    groups: Vec<String>,
}
fn error(code: &str, message: &str) -> VaultError {
    VaultError::new(code, message)
}
fn label(path: &[String]) -> Result<Option<String>> {
    if path.is_empty() {
        return Ok(None);
    }
    if path.len() > 32 {
        return Err(error("VALIDATION", "分组层级过深"));
    }
    let mut parts = vec![];
    for x in path {
        required(x, 512)?;
        parts.push(x.trim().replace('\\', "\\\\").replace('/', "\\/"));
    }
    let label = parts.join("/");
    required(&label, 512)?;
    Ok(Some(label))
}
fn key(e: &Entry) -> String {
    import::normalized_duplicate_key(&e.title, &e.username, &e.url)
}
fn source_label(path: &[String], native: bool) -> Result<Option<String>> {
    if native && path.len() == 1 {
        required(&path[0], 512)?;
        Ok(Some(path[0].clone()))
    } else {
        label(path)
    }
}
impl VaultEngine {
    pub fn stage_import(&mut self, parsed: ParsedImport, ticket: Ticket) -> Result<ImportPreview> {
        self.check_ticket(ticket)?;
        let d = self.current_data()?;
        let mut existing: HashSet<String> = d.entries.iter().map(key).collect();
        let target_names: HashSet<String> =
            d.groups.iter().map(|g| g.name.to_lowercase()).collect();
        let mut source_groups: BTreeSet<Vec<String>> = parsed
            .groups
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        for e in &parsed.entries {
            if !e.group_path.is_empty() {
                source_groups.insert(e.group_path.clone());
            }
        }
        let group_count = source_groups.len();
        let mut groups = vec![];
        let mut normalized_groups = HashSet::new();
        let mut issues = parsed.issues;
        for path in source_groups {
            match source_label(&path, parsed.native_format){Ok(Some(name))=>{if normalized_groups.insert(name.to_lowercase()){groups.push(name)}},Ok(None)=>{},Err(_)=>issues.push(ImportIssue{row:0,message:"A source group is blank, too long, or exceeds the supported depth; it was excluded.".into()})}
        }
        let valid_groups = groups.len();
        let new_groups = groups
            .iter()
            .filter(|g| !target_names.contains(&g.to_lowercase()))
            .count();
        if d.groups.len() + new_groups > MAX_GROUPS {
            return Err(error("RESOURCE_LIMIT", "导入后分组数量超过上限"));
        }
        let stamp = now();
        let mut accepted = vec![];
        let mut samples = vec![];
        let mut duplicates = 0;
        for s in parsed.entries {
            let group_name = match source_label(&s.group_path, parsed.native_format) {
                Ok(x) => x,
                Err(_) => {
                    issues.push(ImportIssue {
                        row: s.row,
                        message: "The entry's group is invalid; this row was excluded.".into(),
                    });
                    continue;
                }
            };
            let e = Entry {
                id: uuid::Uuid::new_v4().to_string(),
                title: s.title.trim().to_owned(),
                username: s.username,
                password: s.password.to_string(),
                url: s.url.trim().to_owned(),
                notes: s.notes,
                group_id: None,
                favorite: s.metadata.as_ref().is_some_and(|m| m.favorite),
                expires_at: s.expires_at,
                created_at: s.metadata.as_ref().map_or(stamp, |m| m.created_at),
                updated_at: s.metadata.as_ref().map_or(stamp, |m| m.updated_at),
                password_changed_at: s.metadata.as_ref().map_or(stamp, |m| m.password_changed_at),
            };
            if validate_entry(&e).is_err() {
                issues.push(ImportIssue {
                    row: s.row,
                    message: "The entry is not valid for this vault; this row was excluded.".into(),
                });
                continue;
            }
            let duplicate = !existing.insert(key(&e));
            if duplicate {
                duplicates += 1
            }
            if samples.len() < 200 {
                samples.push(ImportSample {
                    title: e.title.clone(),
                    username: e.username.clone(),
                    duplicate,
                });
            }
            accepted.push(PendingEntry {
                entry: e,
                group_name,
            });
        }
        let token = uuid::Uuid::new_v4().to_string();
        let preview = ImportPreview {
            token: token.clone(),
            total: parsed.total,
            valid: accepted.len(),
            duplicates,
            group_count,
            valid_groups,
            new_groups,
            headers: parsed.headers,
            suggested_mapping: parsed.suggested_mapping,
            issues,
            samples,
        };
        self.preview = Some(StagedImport {
            token,
            ticket,
            created: Instant::now(),
            entries: accepted,
            groups,
        });
        Ok(preview)
    }
    pub fn cancel_import(&mut self, token: Option<&str>) -> Result<()> {
        self.ticket()?;
        if let Some(token) = token {
            if self.preview.as_ref().is_some_and(|p| p.token != token) {
                return Err(error("CANCELLED", "此预览已被较新的预览取代"));
            }
            self.preview = None;
        }
        Ok(())
    }
    pub fn commit_import(
        &mut self,
        token: &str,
        policy: DuplicatePolicy,
        revision: u64,
    ) -> Result<ImportCommit> {
        let t = self.ticket()?;
        let staged = self
            .preview
            .as_ref()
            .ok_or_else(|| error("CANCELLED", "导入预览已失效"))?;
        if staged.token != token {
            return Err(error("CANCELLED", "此预览已被较新的预览取代"));
        }
        if revision != t.revision || staged.ticket.revision != revision {
            return Err(error("CONFLICT", "预览后密码库已改变，请重新预览"));
        }
        if staged.ticket.generation != t.generation
            || staged.created.elapsed() > Duration::from_secs(600)
        {
            return Err(error("CANCELLED", "导入预览已过期"));
        }
        let mut next = self.current_data()?.clone();
        let staged = self.preview.as_ref().expect("preview checked");
        let groups_before = next.groups.len();
        let mut group_ids: HashMap<String, String> = next
            .groups
            .iter()
            .map(|g| (g.name.to_lowercase(), g.id.clone()))
            .collect();
        for name in &staged.groups {
            let normalized = name.to_lowercase();
            if let std::collections::hash_map::Entry::Vacant(v) = group_ids.entry(normalized) {
                let id = uuid::Uuid::new_v4().to_string();
                v.insert(id.clone());
                next.groups.push(Group {
                    id,
                    name: name.clone(),
                });
            }
        }
        let mut by_key: HashMap<String, usize> = next
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| (key(e), i))
            .collect();
        let (mut added, mut updated, mut skipped) = (0, 0, 0);
        for row in &staged.entries {
            let mut e = row.entry.clone();
            e.group_id = row
                .group_name
                .as_ref()
                .and_then(|g| group_ids.get(&g.to_lowercase()).cloned());
            let k = key(&e);
            match (by_key.get(&k).copied(), policy) {
                (Some(_), DuplicatePolicy::Skip) => {
                    skipped += 1;
                    continue;
                }
                (Some(i), DuplicatePolicy::Overwrite) => {
                    let previous = &next.entries[i];
                    e.id = previous.id.clone();
                    e.created_at = previous.created_at;
                    e.favorite = previous.favorite;
                    if previous.password == e.password {
                        e.password_changed_at = previous.password_changed_at;
                    }
                    next.entries[i] = e;
                    updated += 1;
                }
                _ => {
                    if next.entries.len() >= MAX_ENTRIES {
                        return Err(error("RESOURCE_LIMIT", "导入后条目数量超过上限"));
                    }
                    e.id = uuid::Uuid::new_v4().to_string();
                    let i = next.entries.len();
                    next.entries.push(e);
                    by_key.entry(k).or_insert(i);
                    added += 1;
                }
            }
        }
        let groups_added = next.groups.len() - groups_before;
        if added == 0 && updated == 0 && groups_added == 0 && skipped == 0 {
            return Err(error("VALIDATION", "没有可导入的有效条目或新分组"));
        }
        if next.revision >= MAX_SAFE_REVISION {
            return Err(error("RESOURCE_LIMIT", "修订号达到安全整数上限"));
        }
        next.revision += 1;
        next.validate()?;
        let snapshot = self.persist(next, t)?;
        Ok(ImportCommit {
            snapshot,
            added,
            updated,
            skipped,
            groups_added,
        })
    }
}
