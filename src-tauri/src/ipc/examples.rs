// SPDX-License-Identifier: GPL-3.0-or-later
//! Un exemple de chaque type de réponse et d'événement (7.4), sérialisé par
//! `tests/ipc_contract.rs` dans `target/ipc-examples/<Type>.json` et validé
//! par Track B contre `src/ipc/types.ts`.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::error::{ErrorCode, IpcError};
use super::types::*;

fn v<T: serde::Serialize>(x: T) -> Value {
    serde_json::to_value(x).expect("exemple sérialisable")
}

fn diag() -> Diagnostic {
    Diagnostic {
        id: "d0".into(),
        severity: Severity::Error,
        code: DiagnosticCode::UndefinedControlSequence,
        file: Some(FileLoc {
            rel: Some("chapitres/chapitre 1.tex".into()),
            abs: "C:\\Users\\iker\\Mémoire 2026\\chapitres\\chapitre 1.tex".into(),
        }),
        line: Some(12),
        end_line: None,
        message: "Undefined control sequence.".into(),
        detail: Some("l.12 \\dimensionnement\n                     ".into()),
        command: Some("\\dimensionnement".into()),
        package: None,
        log_line: 140,
        raw: "./chapitres/chapitre 1.tex:12: Undefined control sequence.".into(),
        source: DiagnosticSource::Latex,
    }
}

fn pdf_ref() -> PdfDocumentRef {
    PdfDocumentRef {
        build_id: "4f1c2a8e-5b9d-4d3e-9a51-0c2f6b7e8d90".into(),
        url: "https://cartouche.localhost/pdf/4f1c2a8e-5b9d-4d3e-9a51-0c2f6b7e8d90".into(),
        pdf_abs: "C:\\Users\\iker\\Mémoire 2026\\.build\\main.pdf".into(),
        size_bytes: 412_345,
        mtime_ms: 1_794_160_000_000,
        stale: false,
    }
}

fn started() -> CompileStartedEvent {
    CompileStartedEvent {
        job_id: "job-1".into(),
        kind: CompileKind::Build,
        trigger: CompileTrigger::Save,
        recipe: RecipeId::LatexmkPdf,
        root_rel: "main.tex".into(),
        command_line: "latexmk -pdf -synctex=1 -interaction=nonstopmode -file-line-error -outdir=.build -no-shell-escape main.tex".into(),
        started_at_ms: 1_794_160_000_000,
    }
}

fn result() -> CompileResult {
    CompileResult {
        job_id: "job-1".into(),
        kind: CompileKind::Build,
        trigger: CompileTrigger::Save,
        recipe: RecipeId::LatexmkPdf,
        root_rel: "main.tex".into(),
        status: CompileStatusKind::Failure,
        exit_code: Some(12),
        duration_ms: 1840,
        finished_at_ms: 1_794_160_001_840,
        diagnostics: vec![diag()],
        counts: DiagnosticCounts {
            errors: 1,
            warnings: 0,
            bad_boxes: 0,
            infos: 0,
        },
        pdf: Some(pdf_ref()),
        synctex: true,
        log_abs: Some("C:\\Users\\iker\\Mémoire 2026\\.build\\main.log".into()),
        message: None,
    }
}

fn settings_snapshot() -> SettingsSnapshot {
    let d = crate::settings::schema::defaults_for(PerformancePreset::Portable);
    let mut user = serde_json::Map::new();
    user.insert("editor.fontSize".into(), json!(14));
    SettingsSnapshot {
        effective: d.clone(),
        defaults: d,
        user,
        project: None,
    }
}

fn keybindings() -> KeybindingsFile {
    KeybindingsFile {
        version: 1,
        profile: KeyboardProfile::Texstudio,
        overrides: vec![KeybindingOverride {
            command: "compile.build".into(),
            key: Some("F5".into()),
            when: Some(KeyScope::Global),
        }],
    }
}

fn hardware() -> HardwareInfo {
    HardwareInfo {
        ram_bytes: 16 * 1024 * 1024 * 1024,
        cpu_logical: 8,
        gpus: vec![GpuInfo {
            name: "Intel(R) Iris(R) Xe Graphics".into(),
            dedicated_vram_bytes: 128 * 1024 * 1024,
            integrated: true,
        }],
        on_battery: false,
        power_saver: false,
        recommended_preset: PerformancePreset::Portable,
    }
}

fn tex() -> TexDistribution {
    let mut tools = BTreeMap::new();
    tools.insert(
        TexTool::Pdflatex,
        "C:\\texlive\\2026\\bin\\windows\\pdflatex.exe".into(),
    );
    tools.insert(
        TexTool::Latexmk,
        "C:\\texlive\\2026\\bin\\windows\\latexmk.exe".into(),
    );
    TexDistribution {
        kind: TexDistributionKind::Texlive,
        year: Some(2026),
        version: Some("TeX Live 2026".into()),
        bin_dir: Some("C:\\texlive\\2026\\bin\\windows".into()),
        tools,
        perl_usable: true,
        miktex_auto_install: None,
        tectonic_version: None,
    }
}

fn env_item() -> EnvItem {
    EnvItem {
        id: EnvComponentId::Tectonic,
        state: EnvState::Missing,
        label: "Tectonic".into(),
        version: None,
        path: None,
        detail: Some("Télécharger (environ 20 Mo)".into()),
        actions: vec![
            EnvAction::Command {
                label: "Télécharger".into(),
                command: EnvCommand::TectonicDownload,
            },
            EnvAction::Link {
                label: "Installer MiKTeX".into(),
                url: "https://miktex.org/download".into(),
            },
        ],
    }
}

fn root_info() -> RootInfo {
    RootInfo {
        root_rel: Some("main.tex".into()),
        reason: RootReason::IncludesActive,
        candidates: vec!["main.tex".into()],
        magic: texmeta::parse_magic("% !TeX program = xelatex\n% !BIB program = biber\n"),
        recipe: RecipeId::LatexmkXe,
        recipe_from_magic: true,
        includes: vec!["chapitres/intro.tex".into()],
    }
}

fn project_info() -> ProjectInfo {
    ProjectInfo {
        root_dir: "C:\\Users\\iker\\Mémoire 2026".into(),
        name: "Mémoire 2026".into(),
        single_file: false,
        trust: TrustState::Unknown,
        trust_reasons: vec![TrustReason::Latexmkrc],
        root: root_info(),
        has_tex_files: true,
        out_dir: ".build".into(),
        pdf_up_to_date: false,
    }
}

fn outline() -> Outline {
    let s = texmeta::MemSources::new().with("main.tex", "\\documentclass{report}\n\\usepackage{amsmath}\n\\begin{document}\n\\chapter{Intro}\\label{chap:intro}\n% TODO: relire\n\\end{document}\n");
    Outline {
        root_rel: Some("main.tex".into()),
        nodes: texmeta::build_outline("main.tex", &s),
        generated_at_ms: 1_794_160_000_000,
    }
}

fn pty_session() -> PtySession {
    PtySession {
        session_id: "pty-1-abcd1234".into(),
        profile_id: "claude".into(),
        title: "Claude Code 1".into(),
        pid: 4242,
        cwd: "C:\\Users\\iker\\Mémoire 2026".into(),
        exe: "C:\\Users\\iker\\AppData\\Roaming\\npm\\claude.cmd".into(),
        started_at_ms: 1_794_160_000_000,
    }
}

fn ollama_status() -> OllamaStatus {
    OllamaStatus {
        state: OllamaState::Online,
        host: "http://127.0.0.1:11434".into(),
        version: Some("0.13.2".into()),
        binary_path: Some("C:\\Users\\iker\\AppData\\Local\\Programs\\Ollama\\ollama.exe".into()),
        loaded: vec![LoadedModel {
            name: "qwen3.5:4b".into(),
            size_bytes: 3_200_000_000,
            size_vram_bytes: 0,
            expires_at_ms: Some(1_794_160_600_000),
        }],
        checked_at_ms: 1_794_160_000_000,
    }
}

fn stats() -> ChatStats {
    ChatStats {
        prompt_tokens: 1200,
        eval_tokens: 412,
        load_ms: 0,
        prompt_eval_ms: 310,
        eval_ms: 10842,
        total_ms: 11200,
        first_token_ms: Some(330),
        tokens_per_second: Some(38.0),
    }
}

fn turn() -> ChatTurnRecord {
    ChatTurnRecord {
        id: "t1".into(),
        role: ChatRole::Assistant,
        content: "```latex\n\\usepackage{siunitx}\n```".into(),
        model: Some("qwen3.5:4b".into()),
        at_ms: 1_794_160_000_000,
        chips: vec![ContextChip {
            kind: ContextChipKind::Selection,
            label: "Sélection l.53 à 65".into(),
            rel: Some("main.tex".into()),
            from_line: Some(53),
            to_line: Some(65),
            chars: 812,
        }],
        stats: Some(stats()),
        error: None,
    }
}

fn conv_meta() -> ConversationMeta {
    ConversationMeta {
        id: "c0a8".into(),
        title: "Pourquoi cette erreur siunitx".into(),
        model: Some("qwen3.5:4b".into()),
        created_at_ms: 1_794_160_000_000,
        updated_at_ms: 1_794_160_100_000,
        turn_count: 2,
    }
}

/// (nom du type TS, exemple). Plusieurs exemples par type sont suffixés `#n`.
pub fn examples() -> Vec<(&'static str, Value)> {
    let err = IpcError::new(
        ErrorCode::Conflict,
        "« a.tex » a été modifié sur le disque.",
    )
    .with_details(json!({ "diskHash": "0123456789abcdef", "diskMtimeMs": 1_794_160_000_000i64 }));
    vec![
        ("IpcError", v(&err)),
        ("Bootstrap", v(Bootstrap {
            app: AppInfo {
                version: "0.1.0".into(),
                ipc_version: 1,
                platform: Platform::Windows,
                arch: "x86_64".into(),
                config_dir: "C:\\Users\\iker\\AppData\\Roaming\\fr.cartouche.app".into(),
                data_dir: "C:\\Users\\iker\\AppData\\Local\\fr.cartouche.app".into(),
                log_dir: "C:\\Users\\iker\\AppData\\Local\\fr.cartouche.app\\logs".into(),
                debug: true,
                webview_version: Some("131.0.2903.70".into()),
            },
            settings: settings_snapshot(),
            keybindings: keybindings(),
            recent: vec![RecentProject { path: "C:\\Users\\iker\\Mémoire 2026".into(), name: "Mémoire 2026".into(), opened_at_ms: 1_794_160_000_000, single_file: false, exists: true }],
            first_run: false,
            open_request: vec![],
            process_start_at_ms: 1_794_159_999_500,
        })),
        ("MetricsSnapshot", v(MetricsSnapshot {
            process_start_at_ms: 1_794_159_999_500,
            marks: vec![MetricMark { name: "firstPaint".into(), at_ms: 1_794_159_999_820.5 }],
            compile: CompileMetrics { last_duration_ms: Some(1840), last_overhead_ms: Some(180), count: 3 },
            synctex: SynctexMetrics { median_forward_ms: Some(0.4), median_inverse_ms: None, backend: Some(SynctexBackend::Native) },
            ai: AiMetrics { last_first_token_ms: None, last_tokens_per_second: None },
            memory: MemoryMetrics { core_rss_bytes: 41_000_000, webview_rss_bytes: None, pty_count: 0 },
        })),
        ("KeyboardLayoutInfo", v(KeyboardLayoutInfo { klid: Some("0000040C".into()), family: KeyboardFamily::AzertyFr })),
        ("HardwareInfo", v(hardware())),
        ("EnvReport", v(EnvReport { items: vec![env_item()], tex: tex(), hardware: hardware(), detected_at_ms: 1_794_160_000_000 })),
        ("TexDistribution", v(tex())),
        ("TectonicInstall", v(TectonicInstall { path: "C:\\Users\\iker\\AppData\\Local\\fr.cartouche.app\\tools\\tectonic\\tectonic.exe".into(), version: "0.17.0".into() })),
        ("SettingsSnapshot", v(settings_snapshot())),
        ("KeybindingsFile", v(keybindings())),
        ("WorkspaceBlob", json!({ "version": 1, "tabs": ["main.tex"] })),
        ("ProjectInfo", v(project_info())),
        ("RecentProject", v(RecentProject { path: "C:\\x".into(), name: "x".into(), opened_at_ms: 1, single_file: true, exists: false })),
        ("RootInfo", v(root_info())),
        ("FileTreeSnapshot", v(FileTreeSnapshot { entries: vec![FsEntry { rel: "main.tex".into(), kind: EntryKind::File, size_bytes: 2048, mtime_ms: 1_794_160_000_000, role: FileRole::Tex, excluded: false }, FsEntry { rel: ".build".into(), kind: EntryKind::Dir, size_bytes: 0, mtime_ms: 1, role: FileRole::Other, excluded: true }], truncated: false })),
        ("Outline", v(outline())),
        ("JobIdRes", v(JobIdRes { job_id: "s1".into() })),
        ("ReplaceResult", v(ReplaceResult { files_changed: 1, replacements: 3, failed: vec![ReplaceFailure { rel: "b.tex".into(), error: err.clone() }] })),
        ("FileContent", v(FileContent { rel: "main.tex".into(), text: "\\documentclass{article}\n".into(), encoding: TextEncoding::Utf8Bom, eol: Eol::Crlf, mixed_eol: false, hash: "0123456789abcdef".into(), mtime_ms: 1_794_160_000_000, size_bytes: 27, read_only: false })),
        ("WriteResult", v(WriteResult { hash: "fedcba9876543210".into(), mtime_ms: 1_794_160_000_000, size_bytes: 27 })),
        ("FsEntry", v(FsEntry { rel: "figures".into(), kind: EntryKind::Dir, size_bytes: 0, mtime_ms: 1, role: FileRole::Other, excluded: false })),
        ("CompileAck", v(CompileAck { job_id: "job-2".into(), state: CompileAckState::Queued, replaced_job_id: Some("job-1".into()) })),
        ("CompileStatus", v(CompileStatus { running: Some(started()), queued: Some(QueuedCompile { kind: CompileKind::Build, trigger: CompileTrigger::External }), last: Some(result()), last_success_pdf: Some(pdf_ref()) })),
        ("Recipe", v(Recipe { id: RecipeId::LatexmkPdf, label: "latexmk (pdfLaTeX)".into(), engine: RecipeEngine::Pdflatex, available: false, unavailable_reason: Some(crate::compile::recipes::PERL_MISSING.into()), command_preview: "latexmk -pdf main.tex".into() })),
        ("LogText", v(LogText { job_id: "job-1".into(), text: "This is pdfTeX".into(), truncated: false })),
        ("PdfDocumentRef", v(pdf_ref())),
        ("SyncForwardResult", v(SyncForwardResult { build_id: "b".into(), rects: vec![PdfRect { page: 3, x: 90.2, y: 130.5, width: 343.7, height: 9.96 }] })),
        ("SyncInverseResult", v(SyncInverseResult { file: FileLoc { rel: None, abs: "/usr/share/texmf/article.cls".into() }, line: 12, column: None })),
        ("SynctexStatus", v(SynctexStatus { available: true, backend: Some(SynctexBackend::Native), build_id: Some("b".into()), median_query_ms: Some(0.3), reason: None })),
        ("TerminalProfile", v(TerminalProfile {
            id: "claude".into(),
            label: "Claude Code".into(),
            command: "claude".into(),
            args: vec![],
            env: BTreeMap::new(),
            cwd: ProfileCwd::ProjectDir,
            submenu: vec![ProfileSubmenu { label: "x".into(), args: vec!["--y".into()] }],
            builtin: true,
            available: false,
            resolved_exe: None,
            unavailable_reason: Some("claude introuvable dans le PATH, voir Réglages > Agents.".into()),
        })),
        ("PtySession", v(pty_session())),
        ("PtyAttachResult", v(PtyAttachResult { session: pty_session(), backlog: "PS C:\\> ".into() })),
        ("PtyForeground", v(PtyForeground { running: true, name: Some("claude".into()), pid: Some(4343) })),
        ("OllamaStatus", v(ollama_status())),
        ("ModelInfo", v(ModelInfo {
            name: "qwen2.5-coder:1.5b-base".into(),
            digest: "sha256:abc".into(),
            size_bytes: 986_000_000,
            family: Some("qwen2".into()),
            parameter_size: Some("1.5B".into()),
            quantization: Some("Q4_K_M".into()),
            capabilities: vec!["completion".into(), "insert".into()],
            roles: vec![ModelRole::Chat, ModelRole::Fim],
            context_length: Some(32768),
            loaded: false,
            modified_at_ms: 1_794_000_000_000,
        })),
        ("ProviderInfo", v(ProviderInfo {
            id: "openai".into(),
            kind: crate::provider::ProviderKind::OpenaiCompat,
            label: "OpenAI".into(),
            base_url: "https://api.openai.com".into(),
            enabled: true,
            default_model: Some("gpt-4o-mini".into()),
            is_remote: true,
            has_key: true,
        })),
        ("KbSearchHit", v(KbSearchHit {
            doc_id: 7,
            source_kind: "cwl".into(),
            source_path: "cwl/tikz.cwl".into(),
            title: Some("tikz".into()),
            snippet: "\\begin{tikzpicture}...".into(),
            score: 0.82,
            meta: vec![("package".into(), "tikz".into())],
        })),
        ("KbIngestionSummary", v(KbIngestionSummary { added: 3, updated: 0, skipped_same: 2, errors: 0 })),
        ("KbEmbedPendingRes", v(KbEmbedPendingRes { processed: 42 })),
        ("KbStatsInfo", v(KbStatsInfo {
            documents: 12,
            bytes_total: 24_576,
            by_source_kind: vec![
                KbSourceCount { kind: "cwl".into(), count: 7 },
                KbSourceCount { kind: "sty".into(), count: 1 },
                KbSourceCount { kind: "dependency".into(), count: 4 },
            ],
        })),
        ("PullIdRes", v(PullIdRes { pull_id: "p1".into() })),
        ("RequestIdRes", v(RequestIdRes { request_id: "r1".into() })),
        ("ConversationMeta", v(conv_meta())),
        ("Conversation", v(Conversation { meta: conv_meta(), turns: vec![turn()] })),
        ("ChatTurnRecord", v(turn())),
        // Événements.
        ("AppNotification", v(AppNotification { id: "n1".into(), level: NotificationLevel::Info, source: NotificationSource::Project, message: "Plusieurs documents racine possibles.".into(), detail: None, actions: vec![NotificationAction { id: "root-0".into(), label: "main.tex".into() }], sticky: true, progress: None })),
        ("OpenRequestEvent", v(OpenRequestEvent { paths: vec!["C:\\x\\rapport.tex".into()] })),
        ("PowerEvent", v(PowerEvent { on_battery: true, power_saver: true })),
        ("EnvItem", v(env_item())),
        ("DownloadProgressEvent", v(DownloadProgressEvent { received_bytes: 1024, total_bytes: Some(21_060_223) })),
        ("FsChangedEvent", v(FsChangedEvent { changes: vec![FsChange { rel: "sections/a.tex".into(), kind: FsChangeKind::Modified, from_rel: None, entry_kind: EntryKind::File, external: true, hash: Some("0123456789abcdef".into()), mtime_ms: Some(1) }, FsChange { rel: "b.tex".into(), kind: FsChangeKind::Renamed, from_rel: Some("a.tex".into()), entry_kind: EntryKind::File, external: false, hash: None, mtime_ms: None }] })),
        ("SearchResultsEvent", v(SearchResultsEvent { job_id: "s1".into(), rel: "main.tex".into(), matches: vec![SearchMatch { line: 3, column: 7, length: 6, preview: "𝔸é Le Moteur".into(), preview_column: 7 }] })),
        ("SearchDoneEvent", v(SearchDoneEvent { job_id: "s1".into(), total_matches: 1, total_files: 1, truncated: false, duration_ms: 12, error: None })),
        ("CompileStartedEvent", v(started())),
        ("CompileProgressEvent", v(CompileProgressEvent { job_id: "job-1".into(), phase: CompilePhase::Latex, pass: Some(2), elapsed_ms: 900, last_line: Some("(./main.aux)".into()), installing_package: None })),
        ("CompileOutputEvent", v(CompileOutputEvent { job_id: "job-1".into(), stream: OutputStream::Stdout, chunk: "This is pdfTeX\n".into() })),
        ("CompileResult", v(result())),
        ("PackageInstallEvent", v(PackageInstallEvent { job_id: "job-1".into(), package: "siunitx".into(), state: PackageInstallState::Installing })),
        ("PtyExitEvent", v(PtyExitEvent { session_id: "pty-1".into(), exit_code: Some(0) })),
        ("PullProgressEvent", v(PullProgressEvent { pull_id: "p1".into(), model: "qwen3.5:4b".into(), status: "pulling abc".into(), completed_bytes: Some(10), total_bytes: Some(100) })),
        ("PullDoneEvent", v(PullDoneEvent { pull_id: "p1".into(), model: "qwen3.5:4b".into(), ok: false, error: Some(IpcError::cancelled()) })),
        // Canal du chat (union discriminée).
        ("ChatStreamEvent#loading", v(ChatStreamEvent::Loading { model: "qwen3.5:9b".into(), size_bytes: Some(5_400_000_000) })),
        ("ChatStreamEvent#delta", v(ChatStreamEvent::Delta { content: "Bon".into(), thinking: None })),
        ("ChatStreamEvent#done", v(ChatStreamEvent::Done { stats: stats(), done_reason: Some("stop".into()) })),
        ("ChatStreamEvent#error", v(ChatStreamEvent::Error { error: IpcError::new(ErrorCode::Cancelled, "Génération arrêtée.") })),
    ]
}

/// Correspondance événement -> type de charge utile (3.4.6).
pub const EVENT_PAYLOADS: [(&str, &str); 21] = [
    (super::events::APP_NOTIFY, "AppNotification"),
    (super::events::APP_OPEN_REQUEST, "OpenRequestEvent"),
    (super::events::POWER_CHANGED, "PowerEvent"),
    (super::events::ENV_ITEM, "EnvItem"),
    (super::events::TECTONIC_PROGRESS, "DownloadProgressEvent"),
    (super::events::SETTINGS_CHANGED, "SettingsSnapshot"),
    (super::events::PROJECT_ROOT_CHANGED, "RootInfo"),
    (super::events::PROJECT_OUTLINE, "Outline"),
    (super::events::PROJECT_TRUST_CHANGED, "ProjectInfo"),
    (super::events::FS_CHANGED, "FsChangedEvent"),
    (super::events::SEARCH_RESULTS, "SearchResultsEvent"),
    (super::events::SEARCH_DONE, "SearchDoneEvent"),
    (super::events::COMPILE_STARTED, "CompileStartedEvent"),
    (super::events::COMPILE_PROGRESS, "CompileProgressEvent"),
    (super::events::COMPILE_OUTPUT, "CompileOutputEvent"),
    (super::events::COMPILE_FINISHED, "CompileResult"),
    (
        super::events::COMPILE_PACKAGE_INSTALL,
        "PackageInstallEvent",
    ),
    (super::events::PTY_EXIT, "PtyExitEvent"),
    (super::events::OLLAMA_STATUS, "OllamaStatus"),
    (super::events::OLLAMA_PULL_PROGRESS, "PullProgressEvent"),
    (super::events::OLLAMA_PULL_DONE, "PullDoneEvent"),
];
