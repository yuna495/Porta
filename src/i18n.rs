//! All application-owned UI text. Adding a language requires a complete catalog.
use serde::{Deserialize, Serialize};
use std::cell::Cell;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "ja")]
    Ja,
    #[serde(rename = "en", other)]
    En,
}
impl Language {
    pub fn from_lang_id(id: u16) -> Self {
        if id & 0x3ff == 0x11 {
            Self::Ja
        } else {
            Self::En
        }
    }
    pub fn system() -> Self {
        #[cfg(windows)]
        {
            Self::from_lang_id(unsafe {
                windows_sys::Win32::Globalization::GetUserDefaultUILanguage()
            })
        }
        #[cfg(not(windows))]
        {
            Self::En
        }
    }
    pub fn text(self, key: Text) -> &'static str {
        let (ja, en) = key.pair();
        match self {
            Self::Ja => ja,
            Self::En => en,
        }
    }
}
impl Default for Language {
    fn default() -> Self {
        Self::system()
    }
}
thread_local! {static CURRENT:Cell<Language>=Cell::new(Language::system());}
pub fn set(language: Language) {
    CURRENT.with(|l| l.set(language));
}
pub fn current() -> Language {
    CURRENT.with(|l| l.get())
}
pub fn tr(key: Text) -> &'static str {
    current().text(key)
}
macro_rules! catalog{($($key:ident=>($ja:literal,$en:literal)),*$(,)?)=>{
    #[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Text{$($key),*}
    impl Text{pub const ALL:&'static[Self]=&[$(Self::$key),*];fn pair(self)->(&'static str,&'static str){match self{$(Self::$key=>($ja,$en)),*}}}
}}
catalog! {
    LanguageSetting=>("表示言語","Language"),
    HotkeySetting=>("ランチャーのホットキー","Launcher shortcut"),
    AppSettings=>("アプリ設定","App settings"),
    LaunchAtSignIn=>("Windowsログイン時に起動","Launch at Windows sign-in"),
    StartupOldPath=>("別のパスの登録があります。クリックで現在のEXEへ更新します。","A different command is registered. Click to use this executable."),
    StartupBlocked=>("Windows側で無効です。Windowsのスタートアップ設定で変更してください。","Disabled by Windows. Change this in Windows Startup settings."),
    StartupUnknown=>("Windows側の許可状態を確認できません。スタートアップ設定を確認してください。","Windows approval is unknown. Check Windows Startup settings."),
    StartupRemove=>("Portaの自動起動登録を削除","Remove Porta startup registration"),
    StartupFailed=>("自動起動設定を変更・確認できません","Could not change or read startup settings"),
    StartupEnabled=>("自動起動を登録しました。","Startup registration enabled."),
    StartupDisabled=>("自動起動登録を削除しました。","Startup registration removed."),
    ManagerTitle=>("Porta — 管理","Porta — Manage"),
    TrayTip=>("Porta — クリックで管理","Porta — click to manage"),
    Idle=>("変更は「保存」または「適用」で反映します。","Save app edits; Apply appearance changes."),
    Saved=>("保存しました。","Saved."),
    SaveFailed=>("保存できません","Could not save"),
    ReadOnly=>("設定ファイルを保護しています。修復して再起動してください。","The configuration is protected. Repair it and restart Porta."),
    NoLocalData=>("LOCALAPPDATAを取得できません。","LOCALAPPDATA is unavailable."),
    InvalidLocation=>("保存先が不正です。","The configuration location is invalid."),
    ConfigCorrupt=>("設定を読み込めません。元ファイルを保持しています。","Cannot read the configuration. The original file is preserved."),
    Cancelled=>("変更をキャンセルしました。","Change cancelled."),
    ShortcutBusy=>("このキーは使用中または予約済みです。以前の設定を維持しました。","Shortcut unavailable or reserved. The previous one is unchanged."),
    CaptureFailed=>("キー入力を開始できません。もう一度お試しください。","Could not start shortcut capture. Please try again."),
    CaptureWaiting=>("キーを押してください…","Press a shortcut…"),
    CaptureGuide=>("キーの組み合わせを押してください。Escでキャンセルします。","Press a key combination. Esc cancels."),
    HotkeyUnavailable=>("ホットキーを登録できません。歯車メニューから変更してください。","Could not register the shortcut. Change it in the settings menu."),
    HotkeyHint=>("クリックしてホットキーを変更","Click to record a shortcut"),
    LanguageHint=>("表示言語を選択","Choose a display language"),
    Japanese=>("日本語","日本語"),English=>("English","English"),
    Key=>("キー","Key"),
    AddFile=>("ファイル追加","Add files"),AddFolder=>("フォルダ追加","Add folder"),
    Save=>("保存","Save"),Delete=>("削除","Delete"),Cancel=>("キャンセル","Cancel"),
    DeleteConfirm=>("選択したアプリを登録から削除しますか？\n元のファイルは削除されません。","Remove the selected app from Porta?\nThe original file will not be deleted."),
    DetailsClosed=>("詳細設定 ▸","Advanced ▸"),DetailsOpen=>("詳細設定 ▾","Advanced ▾"),
    Apply=>("適用","Apply"),Name=>("表示名","Display name"),Target=>("対象パス","Target path"),
    Arguments=>("起動引数","Arguments"),WorkDirectory=>("作業フォルダ","Working directory"),
    IconPath=>("アイコンのパス","Icon resource path"),IconIndex=>("番号","Index"),
    IconSize=>("アイコン px","Icon (px)"),Columns=>("最大列数","Max columns"),CellSize=>("セル px","Cell (px)"),Opacity=>("不透明度 %","Opacity (%)"),
    Launcher=>("ランチャー","Launcher"),Preview=>("ライブプレビュー","Live preview"),
    PreviewHint=>("クリックで選択・ドラッグで並べ替え・ファイルをドロップして追加","Click to select · Drag to reorder · Drop files to add"),
    PreviewHelp=>("クリックで選択。ドラッグ中もホイールでページを移動できます。","Click to select. Use the wheel to change pages, including while dragging."),
    ZoomHint=>("プレビューの表示倍率","Preview zoom level"),
    PageHint=>("現在のページ / 総ページ数","Current page / total pages"),
    PreviousPage=>("前のページ","Previous page"),NextPage=>("次のページ","Next page"),
    DraftHint=>("外観はプレビューのみ変更。「適用」で保存します。","Appearance is a draft until you choose Apply."),
    AppearanceClosed=>("外観の詳細設定 ▸","Appearance details ▸"),
    AppearanceOpen=>("外観の詳細設定 ▾","Appearance details ▾"),
    BackgroundColor=>("背景色","Background color"),
    CornerRadius=>("ウィンドウ角丸 px","Window radius (px)"),
    Padding=>("外周余白 px","Padding (px)"),
    HoverColor=>("ホバー背景色","Hover color"),
    HoverRadius=>("ホバー角丸 px","Hover radius (px)"),
    BorderOff=>("枠線：無効","Border: off"),BorderOn=>("枠線：有効","Border: on"),
    BorderColor=>("枠線の色","Border color"),
    ResetAppearance=>("外観設定を初期値に戻す","Reset appearance"),
    ColorDialogFailed=>("色選択画面を開けませんでした。","Could not open the color picker."),
    InvalidHex=>("色は #RRGGBB で指定してください。有効な色を維持しています。","Use #RRGGBB. The last valid color is retained."),
    InvalidAppearance=>("角丸・余白は0–32px、ホバー角丸は0–24pxで指定してください。","Use radius/padding 0–32px and hover radius 0–24px."),
    InvalidSettings=>("アイコン16–64、列1–12、セルはアイコン+8〜96、不透明度40–100で指定してください。","Use icon 16–64, columns 1–12, cell icon+8–96, opacity 40–100."),
    NumericSettings=>("外観設定には数値を入力してください。","Enter numbers for the appearance settings."),
    DragGuide=>("挿入位置で離してください。Escまたは領域外でキャンセルします。","Release at the insertion marker. Esc or dropping outside cancels."),
    DragCancelled=>("並べ替えをキャンセルしました。","Reordering cancelled."),
    Reordered=>("表示順を保存しました。","Order saved."),
    EmptyPreview=>("ここにファイル・ショートカットをドロップ\nまたは上のボタンから登録","Drop files or shortcuts here\nor use the buttons above"),
    SelectOrAdd=>("上のアイコンを選択するか、アプリを登録してください。","Select an icon above, or add an app."),
    Edit=>("編集","Edit"),
    NeedPath=>("対象パスを入力してください。","Enter a target path."),
    NeedNamePath=>("表示名と対象パスを入力してください。","Enter a display name and target path."),
    NeedIconIndex=>("アイコン番号は整数で指定してください。","Enter an integer for the icon index."),
    NeedSelection=>("編集するアプリを一覧から選択してください。","Select an app to edit."),
    FileFilter=>("アプリ・ショートカット\0*.exe;*.lnk;*.url\0すべて\0*.*\0","Apps and shortcuts\0*.exe;*.lnk;*.url\0All files\0*.*\0"),
    FolderPicker=>("登録するフォルダを選択してください","Select a folder to add"),
    LaunchFailed=>("起動できません。対象の存在と関連付けを確認してください。","Could not launch the item. Check its location and file association."),
    ShortcutReadFailed=>("ショートカットを読み込めません","Could not read the shortcut"),
    OpenLauncher=>("ランチャーを開く","Open launcher"),Manage=>("管理画面","Manage apps"),Exit=>("終了","Exit"),
    WindowFailed=>("ウィンドウを作成できません。","Could not create a window."),
    SingletonFailed=>("多重起動防止の初期化に失敗しました。","Could not initialize the single-instance guard."),
    ComFailed=>("COMの初期化に失敗しました。","Could not initialize COM."),
    TrayFailed=>("通知領域に登録できませんでした。","Could not add the notification-area icon.")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn os_language_mapping() {
        assert_eq!(Language::from_lang_id(0x0411), Language::Ja);
        for l in [0x0409, 0x0809, 0x040c, 0x0804] {
            assert_eq!(Language::from_lang_id(l), Language::En);
        }
    }
    #[test]
    fn complete_catalog() {
        for key in Text::ALL {
            assert!(!Language::Ja.text(*key).is_empty());
            assert!(!Language::En.text(*key).is_empty());
        }
    }
    #[test]
    fn language_roundtrip() {
        assert_eq!(serde_json::to_string(&Language::Ja).unwrap(), "\"ja\"");
        assert_eq!(
            serde_json::from_str::<Language>("\"en\"").unwrap(),
            Language::En
        );
        assert_eq!(
            serde_json::from_str::<Language>("\"future\"").unwrap(),
            Language::En
        );
    }
}
