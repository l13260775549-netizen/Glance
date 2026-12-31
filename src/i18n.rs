//! Local display strings. Language choices never touch the task reader or MCP.
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[serde(rename = "zh-Hans")]
    Zh,
    #[default]
    En,
    Ja,
    De,
}

impl Language {
    pub const ALL: [Self; 4] = [Self::Zh, Self::En, Self::Ja, Self::De];

    pub fn from_tag(tag: &str) -> Option<Self> {
        let primary = tag.trim().split(['-', '_', '.', '@']).next()?;
        Self::ALL
            .into_iter()
            .find(|l| primary.eq_ignore_ascii_case(l.code()))
    }
    pub const fn code(self) -> &'static str {
        match self {
            Self::Zh => "zh",
            Self::En => "en",
            Self::Ja => "ja",
            Self::De => "de",
        }
    }
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::Zh => "简体中文",
            Self::En => "English",
            Self::Ja => "日本語",
            Self::De => "Deutsch",
        }
    }
    pub fn preferred(tags: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        tags.into_iter()
            .find_map(|tag| Self::from_tag(tag.as_ref()))
            .unwrap_or_default()
    }
}

/// An unknown locale should only reset this one setting, not the whole profile.
pub fn read_preference<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Language>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_str()
        .and_then(Language::from_tag))
}

// A missing translation is a compile-time error. Keep native menus, diagnostic
// samples, errors and the custom drawn UI in the same four-column catalogue.
macro_rules! catalog {
    ($($key:ident: $zh:literal, $en:literal, $ja:literal, $de:literal;)+) => {
        #[derive(Debug, Clone, Copy, Eq, PartialEq)]
        pub enum Msg { $($key,)+ }
        #[cfg(test)]
        impl Msg { pub const ALL: &'static [Msg] = &[$(Self::$key,)+]; }
        impl Language {
            pub const fn text(self, msg:Msg) -> &'static str {
                match msg {
                    $(Msg::$key => match self {
                        Self::Zh => $zh, Self::En => $en, Self::Ja => $ja, Self::De => $de,
                    },)+
                }
            }
        }
    }
}

catalog! {
    App: "余光", "Glance", "Glance", "Glance";
    Tray: "余光 · Codex 任务进度", "Glance · Codex task progress", "Glance · Codex のタスク進捗", "Glance · Codex-Aufgabenfortschritt";
    ShowTasks: "查看任务", "Show Tasks", "タスクを表示", "Aufgaben anzeigen";
    MenuSettings: "余光设置…", "Glance Settings…", "Glance の設定…", "Glance-Einstellungen…";
    MenuAvatar: "个人头像…", "Profile Picture…", "プロフィール画像…", "Profilbild…";
    CopyConfig: "复制 MCP 配置", "Copy MCP Configuration", "MCP 設定をコピー", "MCP-Konfiguration kopieren";
    MenuTop: "回到顶部", "Move to Top", "画面上部に移動", "An den oberen Rand";
    MenuQuit: "退出余光", "Quit Glance", "Glance を終了", "Glance beenden";

    Settings: "余光设置", "Glance Settings", "Glance の設定", "Glance-Einstellungen";
    Language: "语言", "Language", "言語", "Sprache";
    System: "系统", "System", "自動", "System";
    Size: "浮窗大小", "Window size", "ウィンドウサイズ", "Fenstergröße";
    Glass: "玻璃透明度", "Glass transparency", "ガラスの透明度", "Glastransparenz";
    AlwaysOnTop: "置于顶层", "Always on top", "常に手前に表示", "Immer im Vordergrund";
    Lock: "锁定位置", "Lock position", "位置を固定", "Position sperren";
    ReduceMotion: "减少动态效果", "Reduce motion", "視差効果を減らす", "Bewegung reduzieren";
    Launch: "启动方式", "Launch", "起動方法", "Startverhalten";
    Manual: "手动", "Manually", "手動", "Manuell";
    Login: "登录时", "At login", "ログイン時", "Bei Anmeldung";
    Follow: "跟随 Codex", "With Codex", "Codex と連動", "Mit Codex";
    ResetLook: "恢复外观", "Reset look", "外観を戻す", "Standardoptik";
    MoveTop: "回到顶部", "Move to top", "上部に移動", "Nach oben";
    Quit: "退出", "Quit", "終了", "Beenden";

    Avatar: "个人头像", "Profile Picture", "プロフィール画像", "Profilbild";
    AvatarHelp: "图片只保存在本机 · 支持直接拖入", "Stored locally · Drop an image here", "この端末にのみ保存 · 画像をドロップ", "Nur lokal gespeichert · Bild hier ablegen";
    PickerTitle: "选择个人头像", "Choose Profile Picture", "プロフィール画像を選択", "Profilbild auswählen";
    Pick: "选择图片", "Choose file", "画像を選択", "Bild wählen";
    Paste: "粘贴", "Paste", "ペースト", "Einfügen";
    Restore: "恢复默认", "Reset", "初期化", "Standard";
    Cancel: "取消", "Cancel", "キャンセル", "Abbrechen";
    Apply: "应用头像", "Use picture", "画像を適用", "Übernehmen";
    LinkFailed: "未能打开会话", "Couldn’t open chat", "チャットを開けません", "Chat nicht geöffnet";
    LinkHelp: "请检查 Codex 是否已安装。", "Check that Codex is installed.", "Codex のインストールをご確認ください。", "Prüfe, ob Codex installiert ist.";
    Close: "关闭", "Close", "閉じる", "Schließen";
    CopyLink: "复制链接", "Copy link", "リンクをコピー", "Link kopieren";

    Idle: "Codex 待机中", "Codex idle", "Codex 待機中", "Codex bereit";
    Tasks: "任务进度", "Task progress", "タスクの進捗", "Aufgabenfortschritt";
    Task: "任务", "Task", "タスク", "Aufgabe";
    Running: "进行中", "In progress", "実行中", "In Arbeit";
    Pending: "等待确认", "Needs input", "確認待ち", "Eingabe nötig";
    Sync: "等待同步", "Waiting for sync", "同期待ち", "Warte auf Daten";
    Slow: "进度缓慢", "Slow progress", "進捗が遅れています", "Langsam";
    Stuck: "暂无进展", "No progress", "進捗なし", "Kein Fortschritt";
    Done: "任务已完成", "Completed", "完了", "Abgeschlossen";
    Failed: "执行失败", "Failed", "失敗", "Fehlgeschlagen";
    Stopped: "已停止", "Stopped", "停止", "Gestoppt";
    Finishing: "正在收尾", "Finishing", "完了処理中", "Abschluss läuft";
    AllSteps: "等待结束", "Waiting for completion", "完了待ち", "Warte auf Abschluss";
    Replanned: "计划已调整", "Plan updated", "計画を更新", "Plan geändert";
    WrappingUp: "正在收尾 · 等待结束", "Finishing up", "完了処理中", "Abschluss läuft";
    Estimate: "根据本轮活动估算", "Based on recent activity", "現在の操作から推定", "Anhand der letzten Aktivitäten";
    SyncHeld: "等待同步 · 进度已保留", "Waiting for sync · Progress saved", "同期待ち · 進捗を保持", "Warte auf Daten · Stand gespeichert";
    Input: "等待授权或输入", "Waiting for approval or input", "承認または入力待ち", "Warte auf Freigabe oder Eingabe";

    SettingsFailed: "设置未保存，请检查权限", "Couldn’t save settings", "設定を保存できません", "Einstellungen nicht gespeichert";
    AvatarFailed: "无法保存头像", "Couldn’t save picture", "画像を保存できません", "Bild konnte nicht gespeichert werden";
    Copied: "已复制 MCP 配置", "MCP configuration copied", "MCP 設定をコピーしました", "MCP-Konfiguration kopiert";
    CopyFailed: "暂时无法复制配置", "Couldn’t copy configuration", "設定をコピーできません", "Kopieren fehlgeschlagen";
    LaunchFailed: "无法设置自启，请检查系统权限", "Can’t change launch settings", "起動方法を変更できません", "Autostart nicht geändert";
    ImageSize: "图片尺寸过大或无效", "Invalid or oversized picture", "画像サイズが大きすぎるか無効です", "Bildgröße ungültig oder zu groß";
    ImageLimit: "请选择 16 MB 以内的图片", "Choose an image up to 16 MB", "16 MB 以下の画像を選択してください", "Bitte ein Bild bis 16 MB wählen";
    ImageUnreadable: "无法读取图片", "Can’t read image", "画像を読み込めません", "Bild nicht lesbar";
    ImageFormat: "仅支持 JPG、PNG 和 WebP", "Use JPG, PNG or WebP", "JPG、PNG、WebP のみ対応", "Nur JPG, PNG oder WebP";
    ImagePixels: "图片超过 3200 万像素", "Image exceeds 32 megapixels", "画像が 3,200 万画素を超えています", "Bild größer als 32 Megapixel";
    ImageDecode: "无法解码图片", "Can’t decode image", "画像をデコードできません", "Bild kann nicht dekodiert werden";
    ImageMissing: "找不到图片", "Image not found", "画像が見つかりません", "Bild nicht gefunden";
    ClipboardBusy: "暂时无法读取剪贴板", "Can’t read clipboard", "クリップボードを読み取れません", "Zwischenablage nicht verfügbar";
    ClipboardEmpty: "剪贴板里没有可用的图片", "No image on the clipboard", "クリップボードに画像がありません", "Kein Bild in der Zwischenablage";
    ClipboardFormat: "不支持此剪贴板图片", "Unsupported clipboard image", "対応していない画像です", "Bildformat nicht unterstützt";

    DemoLogin: "重构登录页", "Login screen", "ログイン画面", "Anmeldung";
    DemoPayment: "修复支付接口", "Payment API", "決済 API", "Zahlungs-API";
    DemoIcons: "导出图标", "Export icons", "アイコン出力", "Icon-Export";
    DemoTests: "整理测试报告", "Test report", "テスト報告", "Testbericht";
    DemoSync: "同步设计稿", "Sync designs", "デザイン同期", "Designabgleich";
    DemoBuild: "构建桌面版", "Desktop build", "アプリのビルド", "Desktop-Build";
    LongDemo: "实现桌面端并行任务进度显示，并验证不同尺寸下的完整标题和会话跳转", "Show progress for parallel tasks and check chat links at all window sizes", "複数タスクの進捗表示と、各ウィンドウサイズでのチャットへの移動を確認する", "Fortschritt paralleler Aufgaben anzeigen und Chatlinks bei verschiedenen Fenstergrößen prüfen";
    DisplaysDemo: "更新 Windows 和 macOS 的多显示器布局", "Update multi-monitor layout for Windows and macOS", "Windows と macOS のマルチディスプレイ対応", "Mehrere Bildschirme unter Windows und macOS unterstützen";
}

impl Language {
    pub fn read_only(self, n: usize) -> String {
        match self {
            Self::Zh => format!("本机只读  ·  {n} 项任务"),
            Self::En => format!(
                "Local, read-only  ·  {n} {}",
                if n == 1 { "task" } else { "tasks" }
            ),
            Self::Ja => format!("ローカル・読み取り専用  ·  {n} 件"),
            Self::De => format!(
                "Lokal, nur Lesezugriff  ·  {n} {}",
                if n == 1 { "Aufgabe" } else { "Aufgaben" }
            ),
        }
    }

    pub fn steps(self, n: u32, total: u32) -> String {
        match self {
            Self::Zh => format!("已完成 {n}/{total} 步"),
            Self::En => format!(
                "{n}/{total} {} done",
                if total == 1 { "step" } else { "steps" }
            ),
            Self::Ja => format!("{n}/{total} ステップ完了"),
            Self::De => format!(
                "{n}/{total} {} fertig",
                if total == 1 { "Schritt" } else { "Schritte" }
            ),
        }
    }

    pub fn actions(self, n: u32) -> String {
        match self {
            Self::Zh => format!("已执行 {n} 项操作"),
            Self::En => format!(
                "{n} {} completed",
                if n == 1 { "action" } else { "actions" }
            ),
            Self::Ja => format!("{n} 件の操作を実行"),
            Self::De => format!(
                "{n} {} ausgeführt",
                if n == 1 { "Aktion" } else { "Aktionen" }
            ),
        }
    }

    pub fn elapsed(self, seconds: u64) -> String {
        let (m, s) = (seconds / 60, seconds % 60);
        match self {
            Self::Zh => format!("{m} 分 {s} 秒"),
            Self::En => format!("{m}m {s}s"),
            Self::Ja => format!("{m}分{s}秒"),
            Self::De => format!("{m} Min. {s} Sek."),
        }
    }
}

pub const DEMO_TITLES: [Msg; 6] = [
    Msg::DemoLogin,
    Msg::DemoPayment,
    Msg::DemoIcons,
    Msg::DemoTests,
    Msg::DemoSync,
    Msg::DemoBuild,
];

// Shared menu order and command IDs. Each platform supplies its own native widgets.
pub const MENU: [(u16, Option<Msg>); 10] = [
    (1, Some(Msg::ShowTasks)),
    (2, Some(Msg::MenuSettings)),
    (6, Some(Msg::MenuAvatar)),
    (8, Some(Msg::CopyConfig)),
    (0, None),
    (3, Some(Msg::AlwaysOnTop)),
    (4, Some(Msg::Lock)),
    (5, Some(Msg::MenuTop)),
    (0, None),
    (7, Some(Msg::MenuQuit)),
];
