import type { Update } from "@tauri-apps/plugin-updater";
import type { CopyResult, DictionaryEntry, DictionaryQueryParams, DictionarySelectionDeleteRequest, DictionarySelectionDeleteResult, DictionaryStats, ExportedUntranslated, I18nDictUpdateInfo, I18nDictUpdateResult, ImportResult, ImportTranslationsResult, InstanceValidation, LlmModelsResponse, LocalizeStartResult, LogEntry, ModTranslationSummary, PackEntry, PackResult, ReadLogsResult, ScanDiffResult, ScanSummary, Settings, TranslateProgress, TranslationJobListItem, TranslationJobState, TranslationResult, ValidationReport } from "../types";
import packageJson from "../../package.json";

const settingsStorageKey = "craftlingo-settings";
let pendingAppUpdate: Update | null = null;

const defaultSettings: Settings = {
  appLanguage: "zh_cn",
  sourceLanguage: "auto",
  targetLanguage: "zh_cn",
  instancePath: "",
  provider: "deepseek",
  baseUrl: "https://api.deepseek.com",
  apiKey: "",
  model: "deepseek-v4-flash",
  temperature: 1.0,
  maxTokens: 0,
  concurrency: 100,
  batchSize: 80,
  timeoutSecs: 180,
  retryCount: 5,
  autoRetryCount: 2,
  rateLimitRpm: 3000,
  preferUserDictionary: true,
  resetMainLogOnStart: true,
  enableDebugLog: false,
  enableHttpLog: false,
  resourcePackNames: [
    "Minecraft-Mod-Language-Modpack-Converted-1.21.1.zip",
    "VMTranslationPack-Converted-1.21.1.zip",
  ],
  outputPackName: "CraftLingo-{{mc_version}}",
  systemPrompt: "",
  uiFont: "system",
  uiTheme: "default",
  uiDarkMode: false,
  i18nDictManifestUrl: "",
};

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Lazy Tauri invoke — only loads the module in Tauri runtime. */
async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke(cmd, args);
}

export async function getSettings(): Promise<Settings> {
  if (!isTauriRuntime()) {
    return loadBrowserSettings();
  }
  return tauriInvoke<Settings>("get_settings");
}

export async function saveSettings(settings: Settings): Promise<void> {
  if (!isTauriRuntime()) {
    localStorage.setItem(settingsStorageKey, JSON.stringify(settings));
    return;
  }
  return tauriInvoke<void>("save_settings", { settings });
}

export async function validateInstance(path: string): Promise<InstanceValidation> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode, please run in Tauri desktop");
  }
  return tauriInvoke<InstanceValidation>("validate_instance", { path });
}

export async function scanInstance(
  path: string,
  sourceLanguage: string,
  targetLanguage: string,
): Promise<ScanSummary> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode, please run in Tauri desktop");
  }
  return tauriInvoke<ScanSummary>("scan_instance", { path, sourceLanguage, targetLanguage });
}



export async function scanAndDiff(
  path: string,
  sourceLanguage: string,
  targetLanguage: string,
): Promise<ScanDiffResult> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<ScanDiffResult>("scan_and_diff", { path, sourceLanguage, targetLanguage });
}

export async function cancelScan(): Promise<void> {
  if (!isTauriRuntime()) return;
  return tauriInvoke<void>("cancel_scan");
}

export async function pickInstanceFolder(locale: string): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return tauriInvoke<string | null>("pick_instance_folder", { locale });
}

export async function fetchLlmModels(baseUrl: string, apiKey: string): Promise<LlmModelsResponse> {
  if (!isTauriRuntime()) {
    return {
      models: [{ id: "deepseek-v4-flash", ownedBy: "deepseek" }],
      sourceUrl: `${baseUrl.replace(/\/$/, "")}/models`,
    };
  }
  return tauriInvoke<LlmModelsResponse>("fetch_llm_models", { baseUrl, apiKey });
}

export async function checkLlmConnection(baseUrl: string, apiKey: string, model: string): Promise<boolean> {
  if (!isTauriRuntime()) {
    return true;
  }
  return tauriInvoke<boolean>("check_llm_connection", { baseUrl, apiKey, model });
}

function loadBrowserSettings(): Settings {
  const raw = localStorage.getItem(settingsStorageKey);
  if (!raw) {
    return defaultSettings;
  }
  try {
    return { ...defaultSettings, ...JSON.parse(raw) };
  } catch {
    return defaultSettings;
  }
}

// ── P2: Dictionary API ────────────────────────────────────────────

export async function searchDictionary(params: DictionaryQueryParams = {}): Promise<DictionaryEntry[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return tauriInvoke<DictionaryEntry[]>("search_dictionary", params as Record<string, unknown>);
}

export async function countDictionary(query: DictionaryQueryParams = {}): Promise<number> {
  if (!isTauriRuntime()) {
    return 0;
  }
  return tauriInvoke<number>("count_dictionary", { query });
}

export async function deleteDictionarySelection(
  request: DictionarySelectionDeleteRequest,
): Promise<DictionarySelectionDeleteResult> {
  if (!isTauriRuntime()) {
    return { removed: 0, remainingLocal: 0 };
  }
  return tauriInvoke<DictionarySelectionDeleteResult>("delete_dictionary_selection", { request });
}

export async function updateDictionaryEntry(id: number, targetText: string): Promise<boolean> {
  if (!isTauriRuntime()) {
    return true;
  }
  return tauriInvoke<boolean>("update_dictionary_entry", { id, targetText });
}

export async function deleteDictionaryEntry(id: number): Promise<boolean> {
  if (!isTauriRuntime()) {
    return true;
  }
  return tauriInvoke<boolean>("delete_dictionary_entry", { id });
}

export async function clearDictionary(): Promise<number> {
  if (!isTauriRuntime()) {
    return 0;
  }
  return tauriInvoke<number>("clear_dictionary");
}

export async function exportDictionary(filePath: string): Promise<number> {
  if (!isTauriRuntime()) {
    return 0;
  }
  return tauriInvoke<number>("export_dictionary", { filePath });
}

export async function importDictionary(filePath: string): Promise<ImportResult> {
  if (!isTauriRuntime()) {
    return { imported: 0, skipped: 0, conflicts: [] };
  }
  return tauriInvoke<ImportResult>("import_dictionary", { filePath });
}

export async function getDictionaryStats(): Promise<DictionaryStats> {
  if (!isTauriRuntime()) {
    return { total: 0, modIds: [] };
  }
  return tauriInvoke<DictionaryStats>("get_dictionary_stats");
}

export async function checkI18nDictUpdate(): Promise<I18nDictUpdateInfo> {
  if (!isTauriRuntime()) {
    return {
      currentTag: null,
      latestTag: "browser-preview",
      latestName: "browser-preview",
      publishedAt: "",
      assetName: "Dict-Sqlite.db",
      referenceEntries: 0,
      updateAvailable: false,
    };
  }
  return tauriInvoke<I18nDictUpdateInfo>("check_i18n_dict_update");
}

export type GlossaryStatus = {
  installed: boolean;
  files: number;
  terms: number;
  updatedAt: string;
  repo: string;
  branch: string;
};

export type GlossaryCheckResult = {
  upToDate: boolean;
  changedFiles: number;
  remoteFiles: number;
};

export async function glossaryStatus(): Promise<GlossaryStatus> {  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<GlossaryStatus>("glossary_status");
}

export async function checkGlossaryUpdate(): Promise<GlossaryCheckResult> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<GlossaryCheckResult>("check_glossary_update");
}

export async function updateGlossary(): Promise<GlossaryStatus> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<GlossaryStatus>("update_glossary");
}

export type GlossaryTerm = {
  source: string;
  target: string;
};

export type GlossaryTermPage = {
  total: number;
  entries: GlossaryTerm[];
};

export async function listGlossaryTerms(
  query: string,
  offset: number,
  limit: number,
): Promise<GlossaryTermPage> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<GlossaryTermPage>("list_glossary_terms", {
    query: query || null,
    offset,
    limit,
  });
}

export type ReferenceDictEntry = {
  sourceText: string;
  targetText: string;
  modId: string;
  key: string;
};

export type ReferenceDictPage = {
  total: number;
  entries: ReferenceDictEntry[];
};

export async function queryReferenceDict(
  query: string,
  offset = 0,
  limit = 200,
): Promise<ReferenceDictPage> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<ReferenceDictPage>("query_reference_dict", { query, offset, limit });
}

export type DictDownloadProgress = {
  phase: "full" | "increment";
  downloaded: number;
  total: number | null;
  percent: number | null;
};

export async function updateI18nDict(
  onProgress?: (progress: DictDownloadProgress) => void,
): Promise<I18nDictUpdateResult> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  let unlisten: (() => void) | undefined;
  if (onProgress) {
    const { listen } = await import("@tauri-apps/api/event");
    unlisten = await listen<DictDownloadProgress>("i18n-dict-progress", (event) => {
      onProgress(event.payload);
    });
  }
  try {
    return await tauriInvoke<I18nDictUpdateResult>("update_i18n_dict");
  } finally {
    unlisten?.();
  }
}

// ── P4: Pack API ──────────────────────────────────────────────────

export async function startTranslation(
  path: string,
  sourceLanguage: string,
  targetLanguage: string,
  scanJobId?: string,
  useLlm = true,
): Promise<number> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode, please run in Tauri desktop");
  }
  return tauriInvoke<number>("start_translation", {
    path,
    sourceLanguage,
    targetLanguage,
    scanJobId: scanJobId ?? null,
    useLlm,
  });
}

export async function cancelTranslation(): Promise<void> {
  if (!isTauriRuntime()) return;
  return tauriInvoke<void>("cancel_translation");
}

/** Dictionary-only run: never calls the LLM; unmatched entries are exported. */
export async function startAutoLocalize(
  path: string,
  sourceLanguage: string,
  targetLanguage: string,
  scanJobId?: string,
): Promise<LocalizeStartResult> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode, please run in Tauri desktop");
  }
  return tauriInvoke<LocalizeStartResult>("start_auto_localize", {
    path,
    sourceLanguage,
    targetLanguage,
    scanJobId: scanJobId ?? null,
  });
}

export async function exportUntranslated(
  jobId: string,
  filePath: string,
): Promise<ExportedUntranslated> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<ExportedUntranslated>("export_untranslated", { jobId, filePath });
}

/** 导出待翻译条目到系统下载目录（无 AI 自动流程使用），返回分片内容便于一键复制。 */
export async function exportUntranslatedToDownloads(
  jobId: string,
): Promise<ExportedUntranslated> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<ExportedUntranslated>("export_untranslated_to_downloads", { jobId });
}

export async function importUntranslatedTranslations(
  jobId: string,
  filePath: string,
): Promise<ImportTranslationsResult> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<ImportTranslationsResult>("import_untranslated_translations", {
    jobId,
    filePath,
  });
}

export async function discardUntranslated(jobId: string): Promise<number> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<number>("discard_untranslated", { jobId });
}

export async function retryFailedEntries(
  jobId: string,
  sourceLanguage: string,
  targetLanguage: string,
): Promise<number> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<number>("retry_failed_entries", { jobId, sourceLanguage, targetLanguage });
}

export async function translateSingleEntry(
  jobId: string | null,
  key: string,
  sourceText: string,
  modName: string,
  modId: string,
  sourceLanguage: string,
  targetLanguage: string,
): Promise<string> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  return tauriInvoke<string>("translate_single_entry", {
    jobId,
    key,
    sourceText,
    modName,
    modId,
    sourceLanguage,
    targetLanguage,
  });
}

export async function getTranslationJob(jobId: string): Promise<TranslationJobState | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return tauriInvoke<TranslationJobState | null>("get_translation_job", { jobId });
}

export async function loadLatestTranslationJob(): Promise<TranslationJobState | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return tauriInvoke<TranslationJobState | null>("load_latest_translation_job");
}

/** Lightweight variant: returns job metadata without the full `entries` list (~350B vs 2MB). */
export async function loadLatestTranslationJobMeta(): Promise<TranslationJobListItem | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return tauriInvoke<TranslationJobListItem | null>("load_latest_translation_job_meta");
}

export async function loadTranslationResults(jobId: string, modId?: string): Promise<TranslationResult[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return tauriInvoke<TranslationResult[]>("load_translation_results", { jobId, modId: modId ?? null });
}

export async function loadTranslationModSummaries(jobId: string): Promise<ModTranslationSummary[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return tauriInvoke<ModTranslationSummary[]>("load_translation_mod_summaries", { jobId });
}

export async function saveTranslationEntry(
  jobId: string,
  key: string,
  modName: string,
  modId: string,
  targetText: string,
): Promise<void> {
  if (!isTauriRuntime()) return;
  return tauriInvoke<void>("save_translation_entry", { jobId, key, modName, modId, targetText });
}



export async function validateTranslation(jobId: string): Promise<ValidationReport> {
  if (!isTauriRuntime()) {
    return { totalEntries: 0, passed: 0, failed: 0, missing: 0, placeholderIssues: [], formatIssues: [] };
  }
  return tauriInvoke<ValidationReport>("validate_translation", { jobId });
}

/** Mark a translation job as reviewed (校对完成). */
export async function markJobReviewed(jobId: string, allowPartial = false): Promise<void> {
  if (!isTauriRuntime()) return;
  return tauriInvoke<void>("mark_job_reviewed", { jobId, allowPartial });
}

export async function copyPackToInstance(
  packZipPath: string,
  instancePath: string,
  overwrite: boolean,
): Promise<CopyResult> {
  if (!isTauriRuntime()) {
    return { success: false, targetPath: "", replaced: false };
  }
  return tauriInvoke<CopyResult>("copy_pack_to_instance", {
    packZipPath, instancePath, overwrite,
  });
}

export async function generatePackFromJob(
  jobId: string,
  targetLanguage: string,
  dryRun: boolean,
  outputDir?: string,
  allowPartial = false,
  includeUntranslated = false,
): Promise<PackResult> {
  if (!isTauriRuntime()) {
    return { outputDir: "", zipPath: "", modCount: 0, entryCount: 0, conflicts: [] };
  }
  return tauriInvoke<PackResult>("generate_pack_from_job", {
    jobId, targetLanguage, dryRun, outputDir: outputDir ?? null, allowPartial, includeUntranslated,
  });
}

// ── Warmup API ───────────────────────────────────────────────

/** Start the app warmup pipeline. Progress is received via Tauri event 'warmup-progress'. */
export async function runWarmup(): Promise<void> {
  if (!isTauriRuntime()) return;
  return tauriInvoke<void>("run_warmup");
}

export async function cancelWarmup(): Promise<void> {
  if (!isTauriRuntime()) return;
  return tauriInvoke<void>("cancel_warmup");
}

// ── Font API ────────────────────────────────────────────────

/** 浏览器预览模式下使用的常见系统字体后备列表 */
const FALLBACK_FONTS = [
  "Arial", "Arial Black", "Calibri", "Cambria", "Candara",
  "Comic Sans MS", "Consolas", "Courier New", "DengXian",
  "FangSong", "Georgia", "Helvetica", "Impact", "KaiTi",
  "Lucida Console", "Lucida Sans Unicode", "Microsoft Sans Serif",
  "Microsoft YaHei", "Microsoft YaHei UI", "NSimSun",
  "Noto Sans", "Noto Sans SC", "Noto Serif", "Noto Serif SC",
  "Palatino Linotype", "Segoe UI", "SimHei", "SimSun",
  "Source Han Sans", "Source Han Sans SC", "Source Han Serif",
  "STKaiti", "STSong", "Tahoma", "Times New Roman",
  "Trebuchet MS", "Verdana", "Wingdings", "Yu Gothic",
];

/** 获取系统已安装的字体列表 */
export async function getSystemFonts(): Promise<string[]> {
  if (!isTauriRuntime()) {
    return FALLBACK_FONTS;
  }
  return tauriInvoke<string[]>("list_fonts");
}

export async function readLogs(): Promise<ReadLogsResult> {
  if (!isTauriRuntime()) {
    return { entries: [], fileSize: 0 };
  }
  return tauriInvoke<ReadLogsResult>("read_logs");
}

export async function openPath(path: string): Promise<void> {
  if (!isTauriRuntime()) {
    window.open(path, "_blank", "noopener,noreferrer");
    return;
  }
  return tauriInvoke<void>("open_path", { path });
}

// ── Updater API ─────────────────────────────────────────────

/** Get the current app version from the Tauri runtime. */
export async function getAppVersion(): Promise<string> {
  if (!isTauriRuntime()) {
    return packageJson.version;
  }
  const { getVersion } = await import("@tauri-apps/api/app");
  return getVersion();
}

/** Check for updates. Returns update info or null if up-to-date. */
export async function checkUpdate(): Promise<{ version: string; body?: string } | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const { check } = await import("@tauri-apps/plugin-updater");
  try {
    const update = await check();
    pendingAppUpdate = update;
    if (!update) return null;
    return { version: update.version, body: update.body };
  } catch (err) {
    // Tauri plugin-updater 将 HTTP 4xx/网络错误统一报告为 ReleaseNotFound
    // 改进错误消息以区分不同失败场景
    const msg = err instanceof Error ? err.message : String(err);
    if (
      msg.includes("Could not fetch a valid release JSON") ||
      /Invalid symbol|expected value|EOF while parsing|trailing characters/i.test(msg)
    ) {
      throw new Error("检查更新失败：更新源返回了非预期内容（镜像可能被限流或返回了验证页），请稍后重试。");
    }
    throw err;
  }
}

/**
 * Download and install the available update.
 * @param onProgress Callback receiving download progress (percent plus raw byte counts).
 */
export type AppUpdateProgress = {
  percent: number;
  downloaded: number;
  total: number;
  /** 当前使用的下载源名称（gh-proxy / ghproxy / ghfast / GitHub）。 */
  source?: string;
};

/** 根据下载地址识别当前下载源名称。 */
function updateSourceName(url: string): string {
  if (/gh-proxy\.com/i.test(url)) return "gh-proxy";
  if (/ghproxy\.net/i.test(url)) return "ghproxy";
  if (/ghfast\.top/i.test(url)) return "ghfast";
  return "GitHub";
}

/**
 * 根据清单里的下载地址生成候选列表。
 * 简体中文优先镜像，其他语言优先官方，官方始终作为最后兜底。
 */
function buildUpdateCandidates(manifestUrl: string, preferMirror: boolean): string[] {
  const wrapped = manifestUrl.match(
    /^https?:\/\/(?:gh-proxy\.com|ghproxy\.net|ghfast\.top)\/(https:\/\/github\.com\/.+)$/i,
  );
  const official = wrapped ? wrapped[1] : manifestUrl;
  if (!/^https:\/\/github\.com\//i.test(official)) {
    return [manifestUrl];
  }
  const mirrors = [
    `https://gh-proxy.com/${official}`,
    `https://ghproxy.net/${official}`,
    `https://ghfast.top/${official}`,
  ].filter((url) => url !== manifestUrl);
  const ordered = preferMirror ? [...mirrors, official] : [official, ...mirrors];
  return Array.from(new Set(ordered));
}

export async function downloadAndInstallUpdate(
  onProgress?: (progress: AppUpdateProgress) => void,
  expectedVersion?: string,
  preferMirror = true,
): Promise<void> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  const { check } = await import("@tauri-apps/plugin-updater");
  let update = pendingAppUpdate;
  if (!update || (expectedVersion && update.version !== expectedVersion)) {
    update = await check();
    pendingAppUpdate = update;
  }
  if (!update) return;

  const platforms = (update.rawJson as { platforms?: Record<string, { signature?: string; url?: string }> })
    ?.platforms;
  const platform = platforms?.["windows-x86_64"] ?? (platforms ? Object.values(platforms)[0] : undefined);
  if (!platform?.signature || !platform?.url) {
    throw new Error("更新清单缺少签名或下载地址");
  }

  const urls = buildUpdateCandidates(platform.url, preferMirror);
  const { listen } = await import("@tauri-apps/api/event");
  const unlisten = await listen<{ url?: string; downloaded: number; total: number }>(
    "update-download-progress",
    (event) => {
      const { url, downloaded, total } = event.payload;
      onProgress?.({
        percent: total > 0 ? Math.min(99, Math.round((downloaded / total) * 100)) : 0,
        downloaded,
        total,
        source: url ? updateSourceName(url) : undefined,
      });
    },
  );

  try {
    await tauriInvoke<string>("download_and_install_update", {
      version: update.version,
      signature: platform.signature,
      urls,
    });
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    throw new Error(`下载更新失败：${msg}`);
  } finally {
    unlisten();
  }

  pendingAppUpdate = null;
  onProgress?.({ percent: 100, downloaded: 0, total: 0 });
}

/** Relaunch the app (used after installing an update). */
export async function relaunchApp(): Promise<void> {
  if (!isTauriRuntime()) {
    throw new Error("Not available in browser preview mode");
  }
  const { relaunch } = await import("@tauri-apps/plugin-process");
  await relaunch();
}
