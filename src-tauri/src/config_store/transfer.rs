//! Template import and export: a JSON array of templates in a file chosen by the user.
//!
//! The ids of an imported file are never read. A template is matched by name (trimmed,
//! case-sensitive): it replaces the existing one, which keeps its id and position so the auto
//! reply rules using it keep working, or it is appended with a fresh id. Names are not unique in
//! the library, so the n-th template of a name in the file matches the n-th one of the library:
//! nothing is dropped and importing an export of the same library changes nothing.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

use super::document::write_atomic;
use super::validation::validate_templates;
use crate::templates::{Template, TemplateId};

/// Far above any real library; protects the app from a wrong file.
pub(super) const MAX_IMPORT_BYTES: u64 = 10 * 1024 * 1024;
/// serde errors can quote file content of any length.
const MAX_ERROR_CHARS: usize = 300;

/// Ids of the library templates touched by an import.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct ImportSummary {
    pub added: Vec<TemplateId>,
    pub replaced: Vec<TemplateId>,
}

/// Writes `templates` to `path`, which must not be the app's own config file.
pub(super) fn write_export(
    path: &Path,
    config_path: &Path,
    templates: &[Template],
) -> Result<(), String> {
    if is_same_file(path, config_path) {
        return Err("This is the configuration file of the app: choose another file".to_string());
    }
    let text = serde_json::to_string_pretty(templates).map_err(|err| err.to_string())?;
    write_atomic(path, text.as_bytes())
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Reads and validates a whole import file. The ids of the result are placeholders.
pub(super) fn read_import(path: &Path) -> Result<Vec<Template>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_IMPORT_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|err| format!("Cannot read {}: {err}", path.display()))?;
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        return Err(format!(
            "The file is too large (the limit is {} MB)",
            MAX_IMPORT_BYTES / 1024 / 1024
        ));
    }
    parse_import(&bytes).map_err(|err| match err.char_indices().nth(MAX_ERROR_CHARS) {
        Some((end, _)) => format!("{}…", &err[..end]),
        None => err,
    })
}

fn parse_import(bytes: &[u8]) -> Result<Vec<Template>, String> {
    // Some Windows editors add a byte order mark, which is not valid JSON.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|err| format!("The file is not valid JSON: {err}"))?;
    let Value::Array(items) = value else {
        return Err("The file must contain a JSON array of templates".to_string());
    };
    if items.is_empty() {
        return Err("The file contains no templates".to_string());
    }
    let templates = items
        .into_iter()
        .enumerate()
        .map(|(index, mut item)| {
            if let Value::Object(fields) = &mut item {
                fields.insert("id".to_string(), format!("import-{index}").into());
            }
            let mut template: Template = serde_json::from_value(item)
                .map_err(|err| format!("template #{}: {err}", index + 1))?;
            template.name = template.name.trim().to_string();
            Ok(template)
        })
        .collect::<Result<Vec<_>, String>>()?;
    validate_templates(&templates)?;
    Ok(templates)
}

/// Applies `imported` to `library` (see the module documentation for the matching rules).
pub(super) fn merge_import(library: &mut Vec<Template>, imported: Vec<Template>) -> ImportSummary {
    let mut taken: HashSet<TemplateId> = library.iter().map(|t| t.id.clone()).collect();
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    // Reversed, so that `pop` gives the positions in library order.
    for (index, template) in library.iter().enumerate().rev() {
        let name = template.name.trim().to_string();
        by_name.entry(name).or_default().push(index);
    }

    let mut summary = ImportSummary::default();
    for mut template in imported {
        match by_name.get_mut(&template.name).and_then(Vec::pop) {
            Some(index) => {
                template.id = library[index].id.clone();
                summary.replaced.push(template.id.clone());
                library[index] = template;
            }
            None => {
                template.id = fresh_id(&taken);
                taken.insert(template.id.clone());
                summary.added.push(template.id.clone());
                library.push(template);
            }
        }
    }
    summary
}

fn fresh_id(taken: &HashSet<TemplateId>) -> TemplateId {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    (0u64..)
        .map(|n| TemplateId::from(format!("tpl-import-{millis:x}-{n}")))
        .find(|id| !taken.contains(id))
        .expect("the counter never runs out")
}
