use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::core::models::{
    ExportedUntranslated, ExportedUntranslatedFile, ImportTranslationsResult, InvalidTranslation,
    UntranslatedEntry,
};
use crate::core::{ai_requirements, jobs, paths, shield};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UntranslatedExportEntry {
    pub entry_id: String,
    pub mod_id: String,
    pub source_file: String,
    pub key: String,
    pub source_text: String,
    #[serde(default)]
    pub target_text: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UntranslatedExport {
    pub schema_version: u32,
    pub job_id: String,
    pub target_language: String,
    pub entries: Vec<UntranslatedExportEntry>,
}

fn read_untranslated(
    root: &std::path::Path,
    job_id: &str,
) -> Result<Vec<UntranslatedEntry>, String> {
    let path = paths::untranslated_path(root, job_id);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取未翻译列表失败 ({}): {e}", path.display()))?;
    let mut entries = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let entry = serde_json::from_str::<UntranslatedEntry>(line)
            .map_err(|e| format!("解析未翻译条目失败: {e}"))?;
        entries.push(entry);
    }
    Ok(entries)
}

fn write_untranslated(
    root: &std::path::Path,
    job_id: &str,
    entries: &[UntranslatedEntry],
) -> Result<(), String> {
    let path = paths::untranslated_path(root, job_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建未翻译目录失败 ({}): {e}", parent.display()))?;
    }
    let mut buf = String::with_capacity(entries.len() * 160);
    for entry in entries {
        buf.push_str(
            &serde_json::to_string(entry).map_err(|e| format!("序列化未翻译条目失败: {e}"))?,
        );
        buf.push('\n');
    }
    std::fs::write(&path, buf).map_err(|e| format!("写入未翻译列表失败 ({}): {e}", path.display()))
}

/// Export all untranslated entries of a localize job into a single JSON file.
#[tauri::command]
pub fn export_untranslated(
    job_id: String,
    file_path: String,
) -> Result<ExportedUntranslated, String> {
    info!(
        "export_untranslated: job_id={}, file_path={}",
        job_id, file_path
    );
    let root = paths::runtime_root().map_err(|e| e.to_string())?;
    match export_untranslated_to_path(&root, &job_id, std::path::Path::new(&file_path)) {
        Ok(result) => {
            info!("export_untranslated: exported {} entries", result.total);
            Ok(result)
        }
        Err(err) => {
            tracing::error!("export_untranslated failed: {err}");
            Err(err)
        }
    }
}

/// 导出待翻译条目到系统下载目录，供无 AI 自动流程直接使用（并支持一键复制）。
#[tauri::command]
pub fn export_untranslated_to_downloads(
    app: tauri::AppHandle,
    job_id: String,
) -> Result<ExportedUntranslated, String> {
    use tauri::Manager;
    let download_dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("获取下载目录失败: {e}"))?;
    let target_dir = download_dir.join("CraftLingo_待翻译").join(&job_id);
    std::fs::create_dir_all(&target_dir)
        .map_err(|e| format!("创建导出目录失败 ({}): {e}", target_dir.display()))?;
    let root = paths::runtime_root().map_err(|e| e.to_string())?;
    let result = export_untranslated_to_path(&root, &job_id, &target_dir.join("untranslated.json"))?;
    info!(
        "export_untranslated_to_downloads: job_id={}, entries={}, dir={}",
        job_id,
        result.total,
        target_dir.display()
    );
    Ok(result)
}

/// 导出分片的行数基准（约 1000 行，按完整条目浮动，绝不截断单条原文/字段）。
const EXPORT_CHUNK_LINES: usize = 1000;

fn serialize_export(
    job_id: &str,
    target_language: &str,
    entries: &[UntranslatedExportEntry],
) -> Result<String, String> {
    let export = UntranslatedExport {
        schema_version: 1,
        job_id: job_id.to_string(),
        target_language: target_language.to_string(),
        entries: entries
            .iter()
            .map(|entry| UntranslatedExportEntry {
                entry_id: entry.entry_id.clone(),
                mod_id: entry.mod_id.clone(),
                source_file: entry.source_file.clone(),
                key: entry.key.clone(),
                source_text: entry.source_text.clone(),
                target_text: String::new(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&export).map_err(|e| format!("序列化导出内容失败: {e}"))
}

/// 按约 `max_lines` 行拆分导出条目；边界落在完整条目上，最后一片可以浮动偏小。
fn chunk_export_entries(
    entries: Vec<UntranslatedExportEntry>,
    max_lines: usize,
) -> Vec<Vec<UntranslatedExportEntry>> {
    let mut chunks: Vec<Vec<UntranslatedExportEntry>> = Vec::new();
    let mut current: Vec<UntranslatedExportEntry> = Vec::new();
    let mut lines = 0usize;
    for entry in entries {
        let entry_lines = serde_json::to_string_pretty(&entry)
            .map(|text| text.lines().count())
            .unwrap_or(1);
        if !current.is_empty() && lines + entry_lines > max_lines {
            chunks.push(std::mem::take(&mut current));
            lines = 0;
        }
        current.push(entry);
        lines += entry_lines;
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// Write the untranslated export JSON used by the UI and by the AI-off auto flow.
///
/// 条目较多时拆成多个文件（`xxx_part1.json`、`xxx_part2.json`…），
/// 每个文件约 1000 行，便于网页版 AI 分批翻译。
pub(crate) fn export_untranslated_to_path(
    root: &std::path::Path,
    job_id: &str,
    file_path: &std::path::Path,
) -> Result<ExportedUntranslated, String> {
    let manager = jobs::JobManager::new(root.to_path_buf());
    let job = manager
        .load(job_id)?
        .ok_or_else(|| format!("任务 {job_id} 未找到"))?;

    let entries = read_untranslated(root, job_id)?;
    let export_entries: Vec<UntranslatedExportEntry> = entries
        .iter()
        .map(|entry| UntranslatedExportEntry {
            entry_id: entry.entry_id.clone(),
            mod_id: entry.mod_id.clone(),
            source_file: entry.source_file.clone(),
            key: entry.key.clone(),
            source_text: entry.source_text.clone(),
            target_text: String::new(),
        })
        .collect();
    let total = export_entries.len();
    let chunks = chunk_export_entries(export_entries, EXPORT_CHUNK_LINES);

    if let Some(parent) = file_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建导出目录失败 ({}): {e}", parent.display()))?;
    }

    let mut files: Vec<ExportedUntranslatedFile> = Vec::new();

    if chunks.len() <= 1 {
        let content = serialize_export(
            job_id,
            &job.target_language,
            chunks.first().map(Vec::as_slice).unwrap_or(&[]),
        )?;
        std::fs::write(file_path, &content)
            .map_err(|e| format!("写入导出文件失败 ({}): {e}", file_path.display()))?;
        files.push(ExportedUntranslatedFile {
            name: file_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("untranslated.json")
                .to_string(),
            path: file_path.to_string_lossy().to_string(),
            content,
        });
    } else {
        let parent = file_path.parent().unwrap_or_else(|| std::path::Path::new("."));
        let stem = file_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("untranslated");
        let ext = file_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("json");
        for (index, chunk) in chunks.iter().enumerate() {
            let part_name = format!("{stem}_part{}.{}", index + 1, ext);
            let part_path = parent.join(&part_name);
            let content = serialize_export(job_id, &job.target_language, chunk)?;
            std::fs::write(&part_path, &content)
                .map_err(|e| format!("写入导出文件失败 ({}): {e}", part_path.display()))?;
            files.push(ExportedUntranslatedFile {
                name: part_name,
                path: part_path.to_string_lossy().to_string(),
                content,
            });
        }
        info!(
            "export_untranslated: split {} entries into {} files near {} lines",
            total,
            chunks.len(),
            EXPORT_CHUNK_LINES
        );
    }

    if let Some(parent) = file_path.parent() {
        let requirements_path = parent.join("ai翻译要求.txt");
        std::fs::write(
            &requirements_path,
            ai_requirements::render(&job.target_language),
        )
        .map_err(|e| format!("写入 ai翻译要求.txt 失败 ({}): {e}", requirements_path.display()))?;
        info!("export_untranslated: wrote {}", requirements_path.display());
    }

    Ok(ExportedUntranslated {
        total,
        directory: file_path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
        files,
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportItem {
    entry_id: String,
    #[serde(default)]
    target_text: String,
    #[serde(default)]
    mod_id: Option<String>,
    #[serde(default)]
    source_file: Option<String>,
    #[serde(default)]
    key: Option<String>,
}

/// Import externally translated entries back into a localize job.
///
/// Only the job result file is written. The dictionary database is never
/// touched: AI-produced translations must not pollute the exact dictionary.
#[tauri::command]
pub fn import_untranslated_translations(
    job_id: String,
    file_path: String,
) -> Result<ImportTranslationsResult, String> {
    info!(
        "import_untranslated_translations: job_id={}, file_path={}",
        job_id, file_path
    );
    let root = paths::runtime_root().map_err(|e| e.to_string())?;
    import_untranslated_from_path(&root, &job_id, &file_path)
}

fn import_untranslated_from_path(
    root: &std::path::Path,
    job_id: &str,
    file_path: &str,
) -> Result<ImportTranslationsResult, String> {
    let content = std::fs::read_to_string(file_path)
        .map_err(|e| format!("读取导入文件失败 ({}): {e}", file_path))?;
    let raw = content.trim_start_matches('\u{feff}').trim();
    let json_text = if let Some(rest) = raw.strip_prefix("```") {
        let rest = rest.strip_prefix("json").unwrap_or(rest).trim_start();
        rest.trim_end_matches("```").trim()
    } else {
        raw
    };
    let value: serde_json::Value =
        serde_json::from_str(json_text).map_err(|e| format!("解析导入 JSON 失败: {e}"))?;

    let untranslated = read_untranslated(root, job_id)?;

    let mut items: Vec<ImportItem> = Vec::new();
    match value {
        serde_json::Value::Array(array) => {
            for raw_item in array {
                let item: ImportItem = serde_json::from_value(raw_item)
                    .map_err(|e| format!("导入条目格式错误: {e}"))?;
                items.push(item);
            }
        }
        serde_json::Value::Object(mut map) => {
            if let Some(serde_json::Value::Array(array)) = map.remove("entries") {
                for raw_item in array {
                    let item: ImportItem = serde_json::from_value(raw_item)
                        .map_err(|e| format!("导入条目格式错误: {e}"))?;
                    items.push(item);
                }
            } else {
                // 兼容 zh_cn.json 这类平铺的 key → 译文 映射
                for (key, value) in map {
                    if let Some(text) = value.as_str() {
                        items.push(ImportItem {
                            entry_id: String::new(),
                            target_text: text.to_string(),
                            mod_id: None,
                            source_file: None,
                            key: Some(key),
                        });
                    }
                }
                if items.is_empty() {
                    return Err("导入 JSON 缺少 entries 数组，也未找到 key→译文 映射".to_string());
                }
            }
        }
        _ => return Err("导入 JSON 必须是数组或包含 entries 的对象".to_string()),
    }

    let (accepted, mut result, imported_ids) = evaluate_import(&untranslated, &items);
    let remaining: Vec<UntranslatedEntry> = untranslated
        .into_iter()
        .filter(|entry| !imported_ids.contains(&entry.entry_id))
        .collect();
    result.remaining = remaining.len();

    if !accepted.is_empty() {
        jobs::batch_append_results(root, job_id, &accepted)?;
        write_untranslated(root, job_id, &remaining)?;
    }

    if !result.invalid.is_empty() {
        warn!(
            "import_untranslated_translations: imported={}, invalid={}, skipped={}",
            result.imported,
            result.invalid.len(),
            result.skipped
        );
        for invalid in result.invalid.iter().take(10) {
            warn!(
                "import_untranslated_translations: invalid entry {} ({})",
                invalid.entry_id, invalid.reason
            );
        }
    }

    let manager = jobs::JobManager::new(root.to_path_buf());
    let mut job = manager.refresh_counts_from_results(job_id)?;

    // 导入后待翻译条目已全部解决时，视为校对完成，让「打包」页可直接生成资源包。
    if result.imported > 0
        && remaining.is_empty()
        && job.failed_entries == 0
        && job.status == jobs::TranslationStatus::Completed
    {
        job.status = jobs::TranslationStatus::Reviewed;
        job.reviewed = Some(true);
        job.reviewed_at = Some(jobs::now_rfc3339());
        manager.save(&job)?;
    }

    Ok(result)
}

/// Validate import items against the pending untranslated entries.
///
/// Pure (no IO) so the round-trip rules are unit-testable:
/// unknown ids, empty targets, and placeholder mismatches are rejected without
/// touching the dictionary.
fn evaluate_import(
    untranslated: &[UntranslatedEntry],
    items: &[ImportItem],
) -> (
    Vec<jobs::TranslationResult>,
    ImportTranslationsResult,
    HashSet<String>,
) {
    let index: HashMap<&str, &UntranslatedEntry> = untranslated
        .iter()
        .map(|entry| (entry.entry_id.as_str(), entry))
        .collect();

    let mut result = ImportTranslationsResult::default();
    let mut accepted: Vec<jobs::TranslationResult> = Vec::new();
    let mut imported_ids: HashSet<String> = HashSet::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    for item in items {
        let requested_id = item.entry_id.trim();
        if requested_id.is_empty() && item.key.is_none() {
            result.invalid.push(InvalidTranslation {
                entry_id: item.entry_id.clone(),
                reason: "missingId".to_string(),
            });
            continue;
        }
        // Prefer the stable entry id, then fall back to modId/sourceFile/key so
        // files edited by external tools still round-trip when ids change.
        let source = index.get(requested_id).copied().or_else(|| {
            let key = item.key.as_deref()?;
            untranslated.iter().find(|entry| {
                entry.key == key
                    && item
                        .mod_id
                        .as_deref()
                        .map_or(true, |mod_id| entry.mod_id == mod_id)
                    && item
                        .source_file
                        .as_deref()
                        .map_or(true, |source_file| entry.source_file == source_file)
            })
        });
        let Some(source) = source else {
            result.invalid.push(InvalidTranslation {
                entry_id: item.entry_id.clone(),
                reason: "unknownEntry".to_string(),
            });
            continue;
        };
        let source_id = source.entry_id.clone();
        if !seen_ids.insert(source_id.clone()) {
            result.skipped += 1;
            continue;
        }
        let target_text = item.target_text.trim();
        if target_text.is_empty() {
            result.invalid.push(InvalidTranslation {
                entry_id: item.entry_id.clone(),
                reason: "emptyTarget".to_string(),
            });
            continue;
        }
        let shielded = shield::protect(&source.source_text);
        if !shield::validate(&shielded.tokens, target_text) {
            result.invalid.push(InvalidTranslation {
                entry_id: item.entry_id.clone(),
                reason: "placeholderMismatch".to_string(),
            });
            continue;
        }

        accepted.push(jobs::TranslationResult {
            key: source.key.clone(),
            source_text: source.source_text.clone(),
            target_text: target_text.to_string(),
            mod_id: source.mod_id.clone(),
            mod_name: source.mod_name.clone(),
            source_type: "imported".to_string(),
            source_file: source.source_file.clone(),
        });
        imported_ids.insert(source_id);
        result.imported += 1;
    }

    (accepted, result, imported_ids)
}

/// Drop all pending untranslated entries for a localize job.
#[tauri::command]
pub fn discard_untranslated(job_id: String) -> Result<usize, String> {
    info!("discard_untranslated: job_id={}", job_id);
    let root = paths::runtime_root().map_err(|e| e.to_string())?;
    let entries = read_untranslated(&root, &job_id)?;
    write_untranslated(&root, &job_id, &[])?;
    Ok(entries.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(id: &str, text: &str) -> UntranslatedEntry {
        UntranslatedEntry {
            entry_id: id.to_string(),
            mod_id: "examplemod".to_string(),
            mod_name: "examplemod.jar".to_string(),
            key: format!("item.{id}"),
            source_file: "assets/examplemod/lang/en_us.json".to_string(),
            format: "json".to_string(),
            language: "en_us".to_string(),
            source_text: text.to_string(),
        }
    }

    fn item(id: &str, target: &str) -> ImportItem {
        ImportItem {
            entry_id: id.to_string(),
            target_text: target.to_string(),
            mod_id: None,
            source_file: None,
            key: None,
        }
    }

    #[test]
    fn imports_key_value_lang_map_by_key() {
        let pending = vec![pending("a1", "Hello"), pending("a2", "Open %s")];
        let items = vec![
            ImportItem {
                entry_id: String::new(),
                target_text: "你好".to_string(),
                mod_id: None,
                source_file: None,
                key: Some("item.a1".to_string()),
            },
            ImportItem {
                entry_id: String::new(),
                target_text: "打开 %s".to_string(),
                mod_id: None,
                source_file: None,
                key: Some("item.a2".to_string()),
            },
        ];
        let (accepted, result, ids) = evaluate_import(&pending, &items);
        assert_eq!(result.imported, 2);
        assert!(result.invalid.is_empty());
        assert_eq!(accepted.len(), 2);
        assert_eq!(ids.len(), 2);
    }

    #[test]
    fn export_chunks_keep_entries_whole() {
        let entries: Vec<UntranslatedExportEntry> = (0..150)
            .map(|index| UntranslatedExportEntry {
                entry_id: format!("id{index}"),
                mod_id: "examplemod".to_string(),
                source_file: "assets/examplemod/lang/en_us.json".to_string(),
                key: format!("item.id{index}"),
                source_text: format!("Source text number {index}"),
                target_text: String::new(),
            })
            .collect();

        let chunks = chunk_export_entries(entries, EXPORT_CHUNK_LINES);
        assert!(chunks.len() > 1, "expected multiple export files");
        assert_eq!(chunks.iter().map(Vec::len).sum::<usize>(), 150);
        let mut seen = std::collections::HashSet::new();
        for chunk in &chunks {
            assert!(!chunk.is_empty());
            let lines = serialize_export("job", "zh_cn", chunk)
                .unwrap()
                .lines()
                .count();
            assert!(lines <= EXPORT_CHUNK_LINES + 12, "chunk too large: {lines}");
            for entry in chunk {
                assert!(seen.insert(entry.entry_id.clone()), "duplicate entry");
            }
        }
        assert_eq!(seen.len(), 150);
    }

    #[test]
    fn e2e_import_roundtrip_with_real_mod_jar() {
        // 可选的真实模组回归测试：设置 CRAFTLINGO_TEST_JAR 为 .jar 路径后运行。
        let Some(jar) = std::env::var("CRAFTLINGO_TEST_JAR")
            .ok()
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_file())
        else {
            eprintln!("skip: CRAFTLINGO_TEST_JAR not set");
            return;
        };
        let jar = jar.as_path();

        let root = std::env::temp_dir().join("craftlingo_import_e2e");
        let _ = std::fs::remove_dir_all(&root);
        let instance = root.join("instance");
        std::fs::create_dir_all(instance.join("mods")).unwrap();
        std::fs::create_dir_all(instance.join("resourcepacks")).unwrap();
        std::fs::copy(jar, instance.join("mods").join("let_it_walk-1.0.0.jar")).unwrap();

        let summary = crate::core::scanner::scan_instance(
            instance.to_string_lossy().to_string(),
            "en_us".to_string(),
            "zh_cn".to_string(),
            Vec::new(),
            &|| false,
            &|_| {},
        )
        .expect("scan real mod jar");
        eprintln!(
            "scan: mods={}, pending={}, target_entries={}",
            summary.mods.len(),
            summary.actual_pending_entries,
            summary.total_target_entries
        );
        assert!(summary.actual_pending_entries > 0);

        let scan_id = summary.job_id.clone();
        std::fs::create_dir_all(crate::core::paths::jobs_dir(&root)).unwrap();
        std::fs::write(
            crate::core::paths::job_state_path(&root, &scan_id),
            serde_json::to_string(&summary).unwrap(),
        )
        .unwrap();

        let job_id = "translate_e2e";
        let manager = jobs::JobManager::new(root.clone());
        manager
            .create_from_scan_with_job_id(&scan_id, job_id)
            .expect("create translation job");

        let (progress_tx, _progress_rx) = std::sync::mpsc::channel();
        let (log_tx, _log_rx) = std::sync::mpsc::channel();
        let (entry_tx, _entry_rx) = std::sync::mpsc::channel();
        let config = crate::core::models::PipelineConfig {
            root: root.clone(),
            instance_path: instance.to_string_lossy().to_string(),
            source_language: "en_us".to_string(),
            target_language: "zh_cn".to_string(),
            scan_job_id: Some(scan_id),
            resource_pack_names: Vec::new(),
            i18n_reference_db_path: None,
            llm: None,
            localize_only: true,
        };
        let cancel = crate::core::pipeline::CancelToken::new();
        cancel.register_task(job_id);
        let pipeline_result = crate::core::pipeline::run_pipeline(
            config,
            job_id,
            &cancel,
            progress_tx,
            log_tx,
            entry_tx,
        )
        .expect("localize pipeline");
        eprintln!(
            "pipeline: completed={}, non_llm={}",
            pipeline_result.completed, pipeline_result.non_llm_count
        );

        let pending = read_untranslated(&root, job_id).unwrap();
        assert!(!pending.is_empty(), "expected untranslated entries");

        let export_path = root.join("untranslated_export.json");
        let export_result = export_untranslated_to_path(&root, job_id, &export_path).unwrap();
        assert_eq!(export_result.total, pending.len());
        assert!(!export_result.files.is_empty());
        for file in &export_result.files {
            assert!(std::path::Path::new(&file.path).is_file());
            assert!(!file.content.is_empty());
        }

        // 导出会按约 1000 行分片，合并所有分片来构造待导入文件
        let mut merged: Vec<serde_json::Value> = Vec::new();
        for index in 1..=1000 {
            let part = root.join(format!("untranslated_export_part{index}.json"));
            if !part.exists() {
                break;
            }
            let value: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&part).unwrap()).unwrap();
            let entries = value["entries"].as_array().unwrap();
            assert!(!entries.is_empty(), "empty export part {index}");
            merged.extend(entries.iter().cloned());
        }
        if merged.is_empty() {
            let value: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&export_path).unwrap()).unwrap();
            merged = value["entries"].as_array().unwrap().clone();
        }
        assert_eq!(merged.len(), export_result.total, "chunked export lost entries");

        let mut value = serde_json::json!({
            "schemaVersion": 1,
            "jobId": job_id,
            "targetLanguage": "zh_cn",
            "entries": merged,
        });
        for entry in value["entries"].as_array_mut().unwrap() {
            let source = entry["sourceText"].as_str().unwrap_or("").to_string();
            entry["targetText"] = serde_json::Value::String(format!("{source}（测试）"));
        }
        let mut bytes = vec![0xEFu8, 0xBB, 0xBF];
        bytes.extend(serde_json::to_vec(&value).unwrap());
        std::fs::write(&export_path, bytes).unwrap();

        let result = import_untranslated_from_path(
            &root,
            job_id,
            export_path.to_string_lossy().as_ref(),
        )
        .expect("import translations");
        eprintln!(
            "import: imported={}, invalid={}, skipped={}",
            result.imported,
            result.invalid.len(),
            result.skipped
        );
        assert_eq!(result.imported, export_result.total);
        assert!(result.invalid.is_empty(), "unexpected invalid: {:?}", result.invalid);
        assert_eq!(result.remaining, 0);
        assert!(read_untranslated(&root, job_id).unwrap().is_empty());

        let results = manager.load_results(job_id).unwrap();
        assert_eq!(
            results
                .iter()
                .filter(|entry| entry.source_type == "imported")
                .count(),
            export_result.total
        );

        // 全部导入后应可直接打包：任务无失败条目且已标记校对完成
        let job = manager.load(job_id).unwrap().expect("job");
        assert_eq!(job.completed_entries, export_result.total);
        assert_eq!(job.failed_entries, 0);
        assert_eq!(job.status, jobs::TranslationStatus::Reviewed);
        assert_eq!(job.reviewed, Some(true));
        assert!(
            results
                .iter()
                .filter(|r| !r.target_text.is_empty() && r.source_type != "untranslated")
                .count()
                > 0,
            "expected packable entries"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn accepts_valid_translation_and_keeps_position() {
        let pending = vec![pending("a1", "Hello")];
        let (accepted, result, ids) = evaluate_import(&pending, &[item("a1", "你好")]);
        assert_eq!(result.imported, 1);
        assert!(result.invalid.is_empty());
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].source_file, "assets/examplemod/lang/en_us.json");
        assert_eq!(accepted[0].source_type, "imported");
        assert!(ids.contains("a1"));
    }

    #[test]
    fn rejects_unknown_entry_id() {
        let pending = vec![pending("a1", "Hello")];
        let (accepted, result, _) = evaluate_import(&pending, &[item("nope", "你好")]);
        assert!(accepted.is_empty());
        assert_eq!(result.imported, 0);
        assert_eq!(result.invalid.len(), 1);
        assert_eq!(result.invalid[0].reason, "unknownEntry");
    }

    #[test]
    fn rejects_empty_target() {
        let pending = vec![pending("a1", "Hello")];
        let (accepted, result, _) = evaluate_import(&pending, &[item("a1", "   ")]);
        assert!(accepted.is_empty());
        assert_eq!(result.invalid[0].reason, "emptyTarget");
    }

    #[test]
    fn rejects_placeholder_mismatch() {
        let pending = vec![pending("a1", "Hello %s")];
        let (accepted, result, _) = evaluate_import(&pending, &[item("a1", "你好")]);
        assert!(accepted.is_empty());
        assert_eq!(result.invalid[0].reason, "placeholderMismatch");
    }

    #[test]
    fn accepts_preserved_placeholder() {
        let pending = vec![pending("a1", "Hello %s")];
        let (accepted, result, _) = evaluate_import(&pending, &[item("a1", "你好 %s")]);
        assert_eq!(result.imported, 1);
        assert_eq!(accepted.len(), 1);
    }

    #[test]
    fn duplicate_ids_are_skipped() {
        let pending = vec![pending("a1", "Hello")];
        let (accepted, result, _) =
            evaluate_import(&pending, &[item("a1", "你好"), item("a1", "您好")]);
        assert_eq!(result.imported, 1);
        assert_eq!(result.skipped, 1);
        assert_eq!(accepted.len(), 1);
    }
}
