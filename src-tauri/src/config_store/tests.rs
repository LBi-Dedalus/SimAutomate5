use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use serde_json::{json, Value};

use super::defaults::{builtin_templates, default_auto_reply};
use super::document::{config_path, CONFIG_FILE_NAME, TEMP_COUNTER};
use super::validation::validate_templates;
use super::*;
use crate::auto_reply::{AutoReplyAction, AutoReplyTrigger, RawAutoReplyConfig, RawAutoReplyRule};
use crate::templates::{AutobuildMode, TemplateId, TemplateVariable};

// The tests do not care about revisions: these shadow the file functions with revision 0.
fn load_from(path: &Path) -> Result<RevisionedConfig, String> {
    super::load_from(path, 0)
}

fn save_auto_reply_to(path: &Path, config: &AutoReplyConfig) -> Result<RevisionedConfig, String> {
    super::save_auto_reply_to(path, 0, config)
}

fn set_auto_reply_enabled_in(path: &Path, enabled: bool) -> Result<RevisionedConfig, String> {
    super::set_auto_reply_enabled_in(path, 0, enabled)
}

fn save_templates_to(path: &Path, templates: &[Template]) -> Result<RevisionedConfig, String> {
    super::save_templates_to(path, 0, templates)
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "simautomate-config-test-{}-{}-{}",
        label,
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn sample(id: &str) -> Template {
    Template {
        id: id.into(),
        name: format!("Name {id}"),
        description: String::new(),
        payload: "<ENQ>{{X}}".to_string(),
        variables: vec![TemplateVariable {
            name: "X".to_string(),
            default: "1".to_string(),
        }],
        autobuild: AutobuildMode::DISABLED,
    }
}

#[test]
fn missing_file_seeds_builtins_without_writing() {
    let dir = temp_dir("missing");
    let path = config_path(&dir);
    let loaded = load_from(&path).unwrap();
    assert_eq!(loaded.templates, builtin_templates());
    assert!(!dir.exists());
}

#[test]
fn builtin_hl7_frames_are_single_lines_with_explicit_framing() {
    for template in builtin_templates() {
        assert!(!template.payload.contains('\n'));
        assert!(!template.payload.contains('\r'));
        if template.payload.contains("MSH|") {
            assert!(template.payload.starts_with("<VT>MSH|"));
            assert!(template.payload.ends_with("<CR><FS><CR>"));
        }
    }
    assert!(validate_templates(&builtin_templates()).is_ok());
}

#[test]
fn save_creates_directory_and_round_trips() {
    let dir = temp_dir("roundtrip").join("nested");
    let path = config_path(&dir);
    save_auto_reply_to(&path, &AutoReplyConfig::default()).unwrap();
    save_templates_to(&path, &[sample("a"), sample("b")]).unwrap();
    let loaded = load_from(&path).unwrap();
    assert_eq!(loaded.templates, vec![sample("a"), sample("b")]);
    // No temp file is left behind.
    let leftovers: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(leftovers, vec![CONFIG_FILE_NAME.to_string()]);
    let _ = fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn autobuild_flags_round_trip_through_the_file() {
    let dir = temp_dir("autobuild").join("nested");
    let path = config_path(&dir);
    let mut t = sample("a");
    t.autobuild = AutobuildMode::Enabled { no_etb: true };
    save_auto_reply_to(&path, &AutoReplyConfig::default()).unwrap();
    save_templates_to(&path, &[t.clone(), sample("b")]).unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains("\"autobuild\": true"));
    assert!(raw.contains("\"autobuild_no_etb\": true"));
    let loaded = load_from(&path).unwrap();
    assert_eq!(loaded.templates, vec![t, sample("b")]);
    let _ = fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn save_preserves_unknown_root_fields_and_replaces_existing_file() {
    let dir = temp_dir("unknown");
    fs::create_dir_all(&dir).unwrap();
    let path = config_path(&dir);
    fs::write(
        &path,
        r#"{"theme":{"dark":true},"future":[1,2],"templates":[],"auto_reply":{}}"#,
    )
    .unwrap();
    save_templates_to(&path, &[sample("a")]).unwrap();
    let root: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(root["theme"]["dark"], Value::Bool(true));
    assert_eq!(root["future"], json!([1, 2]));
    assert_eq!(root["templates"].as_array().unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn empty_templates_array_is_respected_not_reseeded() {
    let dir = temp_dir("empty");
    let path = config_path(&dir);
    save_auto_reply_to(&path, &AutoReplyConfig::default()).unwrap();
    save_templates_to(&path, &[]).unwrap();
    let loaded = load_from(&path).unwrap();
    assert!(loaded.templates.is_empty());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn deleted_builtins_are_not_resurrected() {
    let dir = temp_dir("deleted");
    let path = config_path(&dir);
    let mut kept = builtin_templates();
    kept.remove(0);
    save_templates_to(&path, &kept).unwrap();
    let loaded = load_from(&path).unwrap();
    assert_eq!(loaded.templates, kept);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn file_without_templates_key_seeds_builtins() {
    let dir = temp_dir("nokey");
    fs::create_dir_all(&dir).unwrap();
    let path = config_path(&dir);
    fs::write(&path, r#"{"other":1}"#).unwrap();
    let loaded = load_from(&path).unwrap();
    assert_eq!(loaded.templates, builtin_templates());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn malformed_files_are_reported_and_never_overwritten() {
    let cases = [
        "{ not json",
        "[1,2,3]",
        r#"{"templates":"nope"}"#,
        r#"{"templates":[{"id":"a"}]}"#,
        r#"{"templates":[{"id":"a","name":"n","payload":"p","extra":1}]}"#,
        r#"{"templates":[{"id":"a","name":"n","payload":"p"},{"id":"a","name":"m","payload":"q"}]}"#,
    ];
    for (index, content) in cases.iter().enumerate() {
        let dir = temp_dir(&format!("bad{index}"));
        fs::create_dir_all(&dir).unwrap();
        let path = config_path(&dir);
        fs::write(&path, content).unwrap();

        assert!(load_from(&path).is_err(), "load case {index}");
        assert!(
            save_templates_to(&path, &[sample("z")]).is_err(),
            "save case {index}"
        );
        assert_eq!(&fs::read_to_string(&path).unwrap(), content);
        let _ = fs::remove_dir_all(dir);
    }
}

#[test]
fn invalid_templates_are_rejected_before_writing() {
    let dir = temp_dir("invalid");
    let path = config_path(&dir);

    let mut no_name = sample("a");
    no_name.name = "  ".to_string();
    assert!(save_templates_to(&path, &[no_name]).is_err());

    let mut bad_var = sample("a");
    bad_var.variables[0].name = "1 bad".to_string();
    assert!(save_templates_to(&path, &[bad_var]).is_err());

    assert!(save_templates_to(&path, &[sample("a"), sample("a")]).is_err());
    assert!(!path.exists());
}

#[test]
fn write_failure_is_reported_and_leaves_existing_file_intact() {
    let dir = temp_dir("blocked");
    fs::create_dir_all(&dir).unwrap();
    // A directory where the file should be makes the replace fail.
    let path = config_path(&dir);
    fs::create_dir_all(&path).unwrap();
    let err = save_templates_to(&path, &[sample("a")]).unwrap_err();
    assert!(!err.is_empty());
    let leftovers = fs::read_dir(&dir).unwrap().count();
    assert_eq!(leftovers, 1);
    let _ = fs::remove_dir_all(dir);
}

// ── auto_reply ────────────────────────────────────────────────────────

fn rule_with_template(id: &str, template_id: &str) -> RawAutoReplyRule {
    RawAutoReplyRule {
        id: id.to_string(),
        name: format!("Rule {id}"),
        enabled: true,
        trigger: AutoReplyTrigger::Hl7 {
            message_type: "ADT^A01".to_string(),
        },
        condition: None,
        action: AutoReplyAction::Template {
            template_id: template_id.into(),
        },
        delay_ms: 10,
    }
}

fn config_with(rules: Vec<RawAutoReplyRule>, enabled: bool) -> AutoReplyConfig {
    RawAutoReplyConfig { enabled, rules }.parse().unwrap()
}

fn setup_file(label: &str, content: &str) -> (PathBuf, PathBuf) {
    let dir = temp_dir(label);
    fs::create_dir_all(&dir).unwrap();
    let path = config_path(&dir);
    fs::write(&path, content).unwrap();
    (dir, path)
}

#[test]
fn missing_auto_reply_loads_default_rules_without_writing() {
    let dir = temp_dir("ar-missing");
    let path = config_path(&dir);
    let loaded = load_from(&path).unwrap();
    assert_eq!(loaded.auto_reply, default_auto_reply());
    assert!(loaded.auto_reply.enabled() && loaded.auto_reply.rules().len() == 5);
    assert!(loaded.rules.is_enabled());
    assert!(!dir.exists());
}

#[test]
fn default_rules_return_error_when_their_template_is_missing() {
    let (dir, path) = setup_file("ar-default-fallback", r#"{"templates":[]}"#);
    let loaded = load_from(&path);
    assert!(loaded.is_err());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn auto_reply_and_templates_round_trip_and_preserve_each_other_and_unknown_keys() {
    let (dir, path) = setup_file("ar-roundtrip", r#"{"theme":{"dark":true},"future":[1]}"#);
    let config = config_with(vec![rule_with_template("r1", "builtin-hl7-ack-o21")], true);
    // Builtins are effective while the templates key is absent.
    save_auto_reply_to(&path, &config).unwrap();
    let loaded = load_from(&path).unwrap();
    assert_eq!(loaded.auto_reply, config);

    save_templates_to(&path, &builtin_templates()).unwrap();
    let root: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(root["theme"]["dark"], Value::Bool(true));
    assert_eq!(root["future"], json!([1]));
    assert_eq!(root["auto_reply"]["rules"][0]["id"], "r1");
    assert_eq!(root["templates"].as_array().unwrap().len(), 4);
    assert_eq!(load_from(&path).unwrap().auto_reply, config);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn no_auto_reply_rule_round_trips_and_needs_no_template() {
    let (dir, path) = setup_file("ar-none", r#"{"templates":[]}"#);
    let mut quiet = rule_with_template("r1", "unused");
    quiet.action = AutoReplyAction::None;
    quiet.delay_ms = 0;
    let config = config_with(vec![quiet], true);
    save_auto_reply_to(&path, &config).unwrap();
    let root: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        root["auto_reply"]["rules"][0]["action"],
        json!({ "type": "none" })
    );
    let loaded = load_from(&path).unwrap();
    assert_eq!(loaded.auto_reply, config);
    assert!(loaded.rules.is_enabled());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn saving_rules_rejects_missing_or_unusable_template_references() {
    let (dir, path) = setup_file("ar-missingref", r#"{"templates":[],"auto_reply":{}}"#);
    let before = fs::read_to_string(&path).unwrap();
    // Empty explicit list: the builtins are not effective any more.
    let err = save_auto_reply_to(
        &path,
        &config_with(vec![rule_with_template("r1", "builtin-hl7-ack-o21")], true),
    )
    .unwrap_err();
    assert!(
        err.contains("Rule r1") && err.contains("does not exist"),
        "{err}"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), before);

    let mut bad = sample("bad");
    bad.payload = "{{UNSET}}".to_string();
    bad.variables.clear();
    save_templates_to(&path, &[bad]).unwrap();
    let err = save_auto_reply_to(
        &path,
        &config_with(vec![rule_with_template("r1", "bad")], true),
    )
    .unwrap_err();
    assert!(err.contains("unresolved"), "{err}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn template_edit_or_delete_that_breaks_a_rule_is_refused_and_file_untouched() {
    let (dir, path) = setup_file(
        "ar-refused",
        r#"{"other":1,"auto_reply":{"enabled":false,"rules":[]}}"#,
    );
    save_templates_to(&path, &[sample("a"), sample("b")]).unwrap();
    save_auto_reply_to(
        &path,
        &config_with(vec![rule_with_template("r1", "a")], true),
    )
    .unwrap();
    let before = fs::read_to_string(&path).unwrap();

    // Deleting the referenced template.
    let err = save_templates_to(&path, &[sample("b")]).unwrap_err();
    assert_eq!(
        err,
        "Refused: the template \"a\" is used by the auto reply rule \"Rule r1\""
    );
    // Breaking it: a missing variable definition.
    let mut broken = sample("a");
    broken.variables.clear();
    let err = save_templates_to(&path, &[broken, sample("b")]).unwrap_err();
    assert!(
        err.starts_with("Refused: the auto reply rules would no longer work: ")
            && err.contains("Rule r1")
            && err.contains("unresolved"),
        "{err}"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), before);

    let mut cleared = sample("a");
    cleared.variables[0].default.clear();
    save_templates_to(&path, &[cleared, sample("b")]).unwrap();

    // A valid edit and the removal of an unreferenced template are fine and return the
    // rule set to apply.
    let mut edited = sample("a");
    edited.payload = "<ACK>".to_string();
    edited.variables.clear();
    let applied = save_templates_to(&path, &[edited]).unwrap();
    assert!(applied.rules.is_enabled());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn deleting_a_template_used_by_a_default_rule_names_template_and_rule() {
    let (dir, path) = setup_file("ar-default-delete", r#"{"other":1}"#);
    let before = fs::read_to_string(&path).unwrap();
    let remaining: Vec<Template> = builtin_templates()
        .into_iter()
        .filter(|t| t.id != "builtin-hl7-ack-o21")
        .collect();
    let err = save_templates_to(&path, &remaining).unwrap_err();
    assert_eq!(
        err,
        "Refused: the template \"builtin-hl7-ack-o21\" is used by the auto reply rule \"Reply to HL7 messages\""
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn enabling_changes_only_the_flag() {
    let (dir, path) = setup_file("ar-enable", r#"{"templates":[],"auto_reply":{}}"#);
    save_templates_to(&path, &[sample("a")]).unwrap();
    let config = config_with(vec![rule_with_template("r1", "a")], false);
    save_auto_reply_to(&path, &config).unwrap();

    assert!(set_auto_reply_enabled_in(&path, true)
        .unwrap()
        .rules
        .is_enabled());
    let loaded = load_from(&path).unwrap().auto_reply;
    assert!(loaded.enabled());
    assert_eq!(loaded.rules(), config.rules());
    assert!(!set_auto_reply_enabled_in(&path, false)
        .unwrap()
        .rules
        .is_enabled());

    // Without an existing key the default rules are persisted with that flag.
    let (dir2, path2) = setup_file("ar-enable2", r#"{"x":1}"#);
    set_auto_reply_enabled_in(&path2, false).unwrap();
    let loaded = load_from(&path2).unwrap().auto_reply;
    assert!(!loaded.enabled());
    assert_eq!(loaded.rules(), default_auto_reply().rules());
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(dir2);
}

#[test]
fn corrupt_files_are_reported_and_never_overwritten_by_rule_operations() {
    let cases = [
        "{ not json",
        "[]",
        r#"{"auto_reply":"nope"}"#,
        r#"{"auto_reply":{"enabled":true,"rules":[{"id":"r"}]}}"#,
        r#"{"auto_reply":{"enabled":true,"rules":[],"extra":1}}"#,
        r#"{"templates":[{"id":"a"}]}"#,
        r#"{"auto_reply":{"enabled":true,"rules":[{"id":"r","name":"n","enabled":true,"trigger":{"type":"astm_enq"},"action":{"type":"template","template_id":"missing"},"delay_ms":0}]}}"#,
    ];
    for (index, content) in cases.iter().enumerate() {
        let (dir, path) = setup_file(&format!("ar-bad{index}"), content);
        assert!(load_from(&path).is_err(), "load {index}");
        // The last case is well-formed but references a missing template: replacing it by a
        // valid configuration is the way to repair it, so only the other cases refuse.
        if index != cases.len() - 1 {
            assert!(
                save_auto_reply_to(&path, &AutoReplyConfig::default()).is_err(),
                "save {index}"
            );
        }
        assert!(
            set_auto_reply_enabled_in(&path, true).is_err(),
            "enable {index}"
        );
        assert!(
            save_templates_to(&path, &[sample("z")]).is_err(),
            "templates {index}"
        );
        assert_eq!(&fs::read_to_string(&path).unwrap(), content);
        let _ = fs::remove_dir_all(dir);
    }
}

#[test]
fn invalid_rules_cannot_become_a_config() {
    let mut rule = rule_with_template("r1", "builtin-hl7-ack-o21");
    rule.delay_ms = 60_001;
    let raw = RawAutoReplyConfig {
        enabled: true,
        rules: vec![rule],
    };
    assert!(raw.parse().is_err());
}

/// Writes `content` as an import file next to the (not yet existing) config of a fresh store.
fn import_setup(label: &str, content: &str) -> (PathBuf, ConfigStore, PathBuf) {
    let dir = temp_dir(label);
    fs::create_dir_all(&dir).unwrap();
    let source = dir.join("import.json");
    fs::write(&source, content).unwrap();
    let store = ConfigStore::new(config_path(&dir));
    (dir, store, source)
}

#[tokio::test]
async fn import_replaces_by_name_keeping_ids_and_adds_the_others_with_fresh_ids() {
    // The ids of the file are ignored, even when they clash with a saved template or are invalid.
    let (dir, store, source) = import_setup(
        "import-merge",
        r#"[
            {"id":"b","name":" Name a ","payload":"NEW A","description":"d","autobuild":true,"autobuild_no_etb":true,
             "variables":[{"name":"Y","default":"é"}]},
            {"id":7,"name":"Fresh","payload":"F"},
            {"name":"name b","payload":"other case"}
        ]"#,
    );
    store.save_templates(&with_builtins(&[sample("a"), sample("b")])).await.unwrap();
    let (config, summary) = store.import_templates(&source).await.unwrap();

    assert_eq!(summary.replaced, vec![TemplateId::from("a")]);
    assert_eq!(summary.added.len(), 2);
    let n = builtin_templates().len();
    assert_eq!(config.templates.len(), n + 4);
    let a = &config.templates[n];
    assert_eq!((a.id.as_str(), a.name.as_str(), a.payload.as_str()), ("a", "Name a", "NEW A"));
    assert_eq!(a.description, "d");
    assert_eq!(a.autobuild, AutobuildMode::Enabled { no_etb: true });
    assert_eq!(a.variables[0].default, "é");
    assert_eq!(config.templates[n + 1], sample("b"));
    assert_eq!(config.templates[n + 2].name, "Fresh");
    let ids: std::collections::HashSet<_> = config.templates.iter().map(|t| &t.id).collect();
    assert_eq!(ids.len(), n + 4);
    assert_eq!(load_from(&config_path(&dir)).unwrap().templates, config.templates);
    let _ = fs::remove_dir_all(dir);
}

fn with_builtins(extra: &[Template]) -> Vec<Template> {
    [builtin_templates(), extra.to_vec()].concat()
}

#[tokio::test]
async fn import_into_an_unsaved_library_keeps_the_builtins_and_default_rules() {
    let (dir, store, source) = import_setup(
        "import-builtins",
        "\u{feff}[{\"name\":\"ASTM ENQ\",\"payload\":\"<ENQ><CR>\"},{\"name\":\"N\",\"payload\":\"p\"}]",
    );
    let (config, summary) = store.import_templates(&source).await.unwrap();
    assert_eq!(summary.replaced, vec![TemplateId::from("builtin-astm-enq")]);
    assert_eq!(config.templates.len(), builtin_templates().len() + 1);
    assert_eq!(config.auto_reply, default_auto_reply());
    let _ = fs::remove_dir_all(dir);
}

#[tokio::test]
async fn an_export_with_duplicate_names_round_trips_and_restores_every_field() {
    let (dir, store, _) = import_setup("export-roundtrip", "");
    let mut twin = sample("twin");
    twin.name = sample("a").name;
    twin.payload = "<STX>é\n\"{{X}}\"".to_string();
    twin.description = "desc".to_string();
    twin.autobuild = AutobuildMode::Disabled { retained_no_etb: true };
    let library = with_builtins(&[sample("a"), twin]);
    store.save_templates(&library).await.unwrap();
    let target = dir.join("export.json");
    assert_eq!(store.export_templates(&target).await.unwrap(), library.len());

    let (config, summary) = store.import_templates(&target).await.unwrap();
    assert_eq!(config.templates, library);
    assert!(summary.added.is_empty());

    // In another library both twins are added, with their own ids.
    let other = ConfigStore::new(config_path(&dir.join("other")));
    let (config, summary) = other.import_templates(&target).await.unwrap();
    assert_eq!(summary.added.len(), 2);
    let strip = |list: &[Template]| -> Vec<Template> {
        list.iter().cloned().map(|t| Template { id: "".into(), ..t }).collect()
    };
    assert_eq!(strip(&config.templates), strip(&library));
    let _ = fs::remove_dir_all(dir);
}

#[tokio::test]
async fn export_offers_the_builtins_and_refuses_the_config_file() {
    let (dir, store, _) = import_setup("export-builtins", "");
    let target = dir.join("export.json");
    assert_eq!(store.export_templates(&target).await.unwrap(), builtin_templates().len());
    assert!(!config_path(&dir).exists(), "exporting saves nothing");

    assert!(store.export_templates(&config_path(&dir)).await.is_err());
    store.save_templates(&with_builtins(&[sample("a")])).await.unwrap();
    let before = fs::read_to_string(config_path(&dir)).unwrap();
    let err = store.export_templates(&dir.join(".").join(CONFIG_FILE_NAME)).await.unwrap_err();
    assert!(err.contains("configuration file"), "{err}");
    assert_eq!(fs::read_to_string(config_path(&dir)).unwrap(), before);
    let _ = fs::remove_dir_all(dir);
}

#[tokio::test]
async fn export_refuses_every_spelling_of_a_config_file_that_does_not_exist_yet() {
    let (dir, store, _) = import_setup("export-absent-config", "");
    let folder = dir.file_name().unwrap();
    for target in [
        dir.join("CONFIG.json"),
        dir.join("..").join(folder).join("Config.JSON"),
        dir.join("config.json."),
    ] {
        let result = store.export_templates(&target).await;
        assert!(result.is_err(), "{}", target.display());
        assert!(!config_path(&dir).exists());
    }
    // The same name in another folder is fine.
    let other = dir.join("other");
    fs::create_dir_all(&other).unwrap();
    store.export_templates(&other.join("config.json")).await.unwrap();
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_could_not_be_imported_back_is_not_exported() {
    let dir = temp_dir("export-size");
    let target = dir.join("export.json");
    let mut big = sample("a");
    // Several base64 images: a realistic library must fit.
    big.payload = "A".repeat(12 * 1024 * 1024);
    transfer::write_export(&target, &config_path(&dir), &[big.clone()]).unwrap();
    assert_eq!(transfer::read_import(&target).unwrap()[0].payload, big.payload);

    fs::remove_file(&target).unwrap();
    big.payload = "A".repeat(transfer::MAX_FILE_BYTES as usize);
    let err = transfer::write_export(&target, &config_path(&dir), &[big]).unwrap_err();
    assert!(err.contains("too large"), "{err}");
    assert!(!target.exists());
    let _ = fs::remove_dir_all(dir);
}

#[tokio::test]
async fn an_import_refuses_templates_and_variables_that_are_not_objects() {
    let (dir, store, source) = import_setup("import-positional", "");
    for content in [
        r#"[["ignored","ASTM ENQ","","replacement",[],false,false]]"#,
        r#"[{"name":"N","payload":"{{X}}","variables":[["X","1"]]}]"#,
    ] {
        fs::write(&source, content).unwrap();
        let err = store.import_templates(&source).await.unwrap_err();
        assert!(err.contains("must be a JSON object"), "{err}");
    }
    assert!(!config_path(&dir).exists());
    let _ = fs::remove_dir_all(dir);
}

#[tokio::test]
async fn an_invalid_import_changes_nothing() {
    let (dir, store, source) = import_setup("import-invalid", "");
    let saved = store.save_templates(&with_builtins(&[sample("a")])).await.unwrap();
    let before = fs::read_to_string(config_path(&dir)).unwrap();
    let good = r#"{"name":"Name a","payload":"changed"}"#;
    let long = format!(r#"[{{"name":"n","payload":"p","variables":"{}"}}]"#, "é".repeat(5000));
    let cases = [
        ("", "not valid JSON"),
        ("{ nope", "not valid JSON"),
        (r#"{"templates":[]}"#, "JSON array"),
        ("[]", "no templates"),
        ("[1]", "template #1"),
        (&format!(r#"[{good},{{"name":"x"}}]"#), "template #2: missing field `payload`"),
        (&format!(r#"[{good},{{"name":"x","payload":"p","extra":1}}]"#), "unknown field"),
        (&format!(r#"[{good},{{"name":"  ","payload":"p"}}]"#), "name must not be empty"),
        (
            &format!(r#"[{good},{{"name":"x","payload":"p","variables":[{{"name":"1 x"}}]}}]"#),
            "invalid variable name",
        ),
        (&long, "template #1"),
    ];
    for (content, expected) in cases {
        fs::write(&source, content).unwrap();
        let err = store.import_templates(&source).await.unwrap_err();
        assert!(err.contains(expected), "{err}");
        assert!(err.chars().count() <= 301);
    }
    fs::write(&source, b"[\"\xff\"]").unwrap();
    assert!(store.import_templates(&source).await.is_err());
    let file = fs::File::create(&source).unwrap();
    file.set_len(transfer::MAX_FILE_BYTES + 1).unwrap();
    drop(file);
    let err = store.import_templates(&source).await.unwrap_err();
    assert!(err.contains("too large"), "{err}");
    assert!(store.import_templates(&dir.join("absent.json")).await.is_err());

    // A template used by a rule may not be replaced by one the rule cannot fill in.
    fs::write(
        &source,
        format!(r#"[{good},{{"name":"HL7 ACK^O21 - Acknowledgement","payload":"{{{{BAD"}}]"#),
    )
    .unwrap();
    let err = store.import_templates(&source).await.unwrap_err();
    assert!(err.contains("Refused"), "{err}");

    assert_eq!(fs::read_to_string(config_path(&dir)).unwrap(), before);
    assert_eq!(store.load().await.unwrap(), saved);

    // A corrupt config is never overwritten.
    fs::write(&source, format!("[{good}]")).unwrap();
    fs::write(config_path(&dir), "{ broken").unwrap();
    assert!(store.import_templates(&source).await.is_err());
    assert_eq!(fs::read_to_string(config_path(&dir)).unwrap(), "{ broken");
    let _ = fs::remove_dir_all(dir);
}