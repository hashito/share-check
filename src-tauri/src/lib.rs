#[macro_use]
pub mod i18n;
pub mod office;
pub mod xml;

use i18n::Lang;

use std::path::{Path, PathBuf};

/// 重い処理は別のスレッドで。画面から渡された言語は、そのスレッドの中で使う
async fn blocking<T: Send + 'static>(
    lang: Option<String>,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let lang = Lang::parse(lang.as_deref().unwrap_or(""));
    tauri::async_runtime::spawn_blocking(move || i18n::with(lang, f))
        .await
        .map_err(|e| e.to_string())
}

/// ファイルを選ぶ（Windows 標準のダイアログ）
#[tauri::command]
async fn pick_files(
    window: tauri::WebviewWindow,
    lang: Option<String>,
) -> Result<Vec<String>, String> {
    blocking(lang, move || {
        rfd::FileDialog::new()
            .set_title(tr!(
                "調べるファイルを選んでください",
                "Choose files to check"
            ))
            .add_filter(
                tr!(
                    "表計算・プレゼン・文書ファイル",
                    "Spreadsheet, presentation and document files"
                ),
                office::EXTENSIONS,
            )
            .set_parent(&window)
            .pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    })
    .await
}

/// 調べる。フォルダが渡されたら、その中（サブフォルダは見ない）の対応ファイルを調べる
#[tauri::command]
async fn inspect_files(
    paths: Vec<String>,
    lang: Option<String>,
) -> Result<Vec<office::Report>, String> {
    blocking(lang, move || {
        let mut files: Vec<PathBuf> = Vec::new();
        for p in paths.iter().take(500) {
            let p = PathBuf::from(p);
            if p.is_dir() {
                if let Ok(rd) = std::fs::read_dir(&p) {
                    let mut v: Vec<PathBuf> = rd
                        .flatten()
                        .map(|e| e.path())
                        .filter(|f| f.is_file() && supported(f) && !is_temp(f))
                        .collect();
                    v.sort();
                    files.extend(v);
                }
            } else {
                files.push(p);
            }
        }
        files.dedup();
        files
            .into_iter()
            .take(500)
            .map(|f| office::inspect_path(&f))
            .collect()
    })
    .await
}

fn supported(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| office::EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// Office が開いている間に作る "~$名前.xlsx" は対象外
fn is_temp(p: &Path) -> bool {
    p.file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("~$"))
}

#[tauri::command]
async fn clean_file(
    path: String,
    remove: Vec<String>,
    lang: Option<String>,
) -> Result<office::CleanResult, String> {
    blocking(lang, move || office::clean_path(Path::new(&path), &remove)).await?
}

/// 作ったコピーをエクスプローラーで選んだ状態で開く
#[tauri::command]
fn show_in_folder(path: String, lang: Option<String>) -> Result<(), String> {
    let lang = Lang::parse(lang.as_deref().unwrap_or(""));
    i18n::with(lang, || show_in_folder_inner(&path))
}

fn show_in_folder_inner(path: &str) -> Result<(), String> {
    let p = PathBuf::from(path);
    if !p.is_file() || !supported(&p) {
        return Err(tr!("ファイルが見つかりません", "File not found").into());
    }
    std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", p.display()))
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            trf!(
                "エクスプローラーを開けませんでした（{e}）",
                "Could not open File Explorer ({e})"
            )
        })
}

/// Windows の表示言語（"ja" / "en"）。画面の「Windows に合わせる」で使う
#[tauri::command]
fn system_language() -> &'static str {
    i18n::system()
}

/// 画面の言語を変えたときに、ウィンドウの題名も合わせる
#[tauri::command]
fn set_window_language(window: tauri::WebviewWindow, lang: String) -> Result<(), String> {
    let title = i18n::with(Lang::parse(&lang), || {
        tr!("共有前かんたんチェック", "Share Check")
    });
    window.set_title(title).map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            pick_files,
            inspect_files,
            clean_file,
            show_in_folder,
            system_language,
            set_window_language
        ])
        .run(tauri::generate_context!())
        .expect("起動に失敗しました");
}
