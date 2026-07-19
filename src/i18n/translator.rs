use super::Locale;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    NavOverview,
    NavSettings,
    OverviewTitle,
    OverviewSubtitle,
    AddAccount,
    NoAccounts,
    NoAccountsDescription,
    Refresh,
    Refreshing,
    Close,
    More,
    Details,
    Edit,
    Test,
    Disable,
    Enable,
    Delete,
    Cancel,
    Confirm,
    BackOverview,
    Save,
    Saving,
    Apply,
    On,
    Off,
    Enabled,
    Disabled,
    AccountAddTitle,
    AccountEditTitle,
    AccountProvider,
    UnsupportedProvider,
    AccountName,
    AccountEnabled,
    QueryUrl,
    QueryUrlPlaceholder,
    Show,
    Hide,
    TestConnection,
    Testing,
    DiscardTitle,
    DiscardMessage,
    Discard,
    Stay,
    DeleteAccountPrefix,
    DeleteAccountSuffix,
    DeleteAccountMessage,
    TrafficRemaining,
    TrafficUsed,
    TrafficTotal,
    TrafficUnavailable,
    UsageUnknown,
    EstimatedReset,
    LastUpdated,
    Status,
    LastSuccess,
    RecentError,
    TrafficHistory,
    TrafficHistoryUnavailable,
    NoTrafficData,
    Unknown,
    UnknownResetDate,
    NeverFetched,
    Loading,
    Failed,
    Stale,
    OverQuota,
    Available,
    SettingsTitle,
    SettingsSaving,
    SettingsAutomatic,
    General,
    AutoRefresh,
    AutoRefreshDescription,
    RefreshInterval,
    RefreshIntervalDescription,
    RequestTimeout,
    RequestTimeoutDescription,
    CloseToTray,
    CloseToTrayDescription,
    StartMinimized,
    StartMinimizedDescription,
    Appearance,
    Theme,
    ThemeDescription,
    ThemeSystem,
    ThemeLight,
    ThemeDark,
    TrafficUnit,
    TrafficUnitDescription,
    UnitDecimal,
    UnitBinary,
    Language,
    LanguageDescription,
    LanguageZhCn,
    LanguageZhTw,
    LanguageEn,
    Notifications,
    EnableNotifications,
    EnableNotificationsDescription,
    LowThreshold,
    LowThresholdDescription,
    CriticalThreshold,
    CriticalThresholdDescription,
    FailureThreshold,
    FailureThresholdDescription,
    Startup,
    StartWithWindows,
    StartWithWindowsDescription,
    MinutesSuffix,
    SecondsSuffix,
    TimesSuffix,
    TrayRefreshNow,
    TrayOpenOverview,
    TrayExit,
    TrayAutoRefreshDisabled,
    TrayResumeAutoRefresh,
    TrayPauseAutoRefresh,
    TrayDisableStartup,
    TrayEnableStartup,
    StatusSaveAccountFirst,
    StatusInvalidSelectedAccount,
    StatusTestingConnection,
    StatusDeletingAccount,
    StatusUpdatingAccount,
    StatusAutoRefreshDisabled,
    StatusUpdatingStartup,
    StatusSavingChanges,
    StatusRefreshFinished,
    StatusScheduleUpdated,
    StatusAutoRefreshPaused,
    StatusAutoRefreshResumed,
    StatusAccountSaved,
    StatusAccountDeleted,
    StatusAccountUpdated,
    StatusSaved,
    StatusConnectionSucceeded,
    StatusConnectionSuccessful,
    StatusConnectionFailed,
    ErrorAccountSave,
    ErrorAccountDelete,
    ErrorAccountUpdate,
    ErrorSettingsSave,
    ErrorStartupSetting,
    ErrorEditAccount,
    ErrorNumber,
    ErrorRange,
    ErrorCriticalThreshold,
    ValidationNameRequired,
    ValidationNameTooLong,
    ValidationUrlRequired,
    ValidationUrlInvalid,
    ValidationUrlScheme,
    NotificationResetTitle,
    NotificationResetBody,
    NotificationFailureTitle,
    NotificationFailureBody,
    NotificationNormalTitle,
    NotificationLowTitle,
    NotificationCriticalTitle,
    NotificationExhaustedTitle,
    NotificationRemainingBody,
}

struct Entry {
    key: Key,
    en: &'static str,
    zh_cn: &'static str,
    zh_tw: &'static str,
}

macro_rules! entries {
    ($(($key:ident, $en:literal, $zh_cn:literal, $zh_tw:literal)),+ $(,)?) => {
        const ENTRIES: &[Entry] = &[$(Entry { key: Key::$key, en: $en, zh_cn: $zh_cn, zh_tw: $zh_tw }),+];
        pub const ALL_KEYS: &[Key] = &[$(Key::$key),+];
    };
}

entries!(
    (NavOverview, "Overview", "总览", "總覽"),
    (NavSettings, "Settings", "设置", "設定"),
    (OverviewTitle, "Overview", "订阅总览", "訂閱總覽"),
    (
        OverviewSubtitle,
        "Monitor your subscription traffic quotas",
        "监控订阅流量配额",
        "監控訂閱流量配額"
    ),
    (AddAccount, "Add Account", "添加账号", "新增帳號"),
    (
        NoAccounts,
        "No accounts yet",
        "尚未添加账号",
        "尚未新增帳號"
    ),
    (
        NoAccountsDescription,
        "Add an account to monitor traffic quota and reset information.",
        "添加账号后即可监控流量配额和重置时间。",
        "新增帳號後即可監控流量配額和重設時間。"
    ),
    (Refresh, "Refresh", "刷新", "重新整理"),
    (
        Refreshing,
        "Refreshing...",
        "正在刷新...",
        "正在重新整理..."
    ),
    (Close, "Close", "收起", "收合"),
    (More, "More", "更多", "更多"),
    (Details, "Details", "详情", "詳細資料"),
    (Edit, "Edit", "编辑", "編輯"),
    (Test, "Test", "测试", "測試"),
    (Disable, "Disable", "停用", "停用"),
    (Enable, "Enable", "启用", "啟用"),
    (Delete, "Delete", "删除", "刪除"),
    (Cancel, "Cancel", "取消", "取消"),
    (Confirm, "Confirm", "确认", "確認"),
    (BackOverview, "← Overview", "← 返回总览", "← 返回總覽"),
    (Save, "Save", "保存", "儲存"),
    (Saving, "Saving...", "正在保存...", "正在儲存..."),
    (Apply, "Apply", "应用", "套用"),
    (On, "On", "开启", "開啟"),
    (Off, "Off", "关闭", "關閉"),
    (Enabled, "Enabled", "已启用", "已啟用"),
    (Disabled, "Disabled", "已停用", "已停用"),
    (AccountAddTitle, "Add Account", "添加账号", "新增帳號"),
    (AccountEditTitle, "Edit Account", "编辑账号", "編輯帳號"),
    (AccountProvider, "Provider", "服务商", "服務商"),
    (
        UnsupportedProvider,
        "Unsupported provider",
        "不支持的服务商",
        "不支援的服務商"
    ),
    (AccountName, "Account name", "账号名称", "帳號名稱"),
    (AccountEnabled, "Account enabled", "启用账号", "啟用帳號"),
    (QueryUrl, "Query URL", "查询 URL", "查詢 URL"),
    (
        QueryUrlPlaceholder,
        "Enter a query URL",
        "输入查询 URL",
        "輸入查詢 URL"
    ),
    (Show, "Show", "显示", "顯示"),
    (Hide, "Hide", "隐藏", "隱藏"),
    (TestConnection, "Test Connection", "测试连接", "測試連線"),
    (Testing, "Testing...", "正在测试...", "正在測試..."),
    (
        DiscardTitle,
        "Discard unsaved changes?",
        "放弃未保存的更改？",
        "放棄未儲存的變更？"
    ),
    (
        DiscardMessage,
        "Your account changes have not been saved.",
        "账号更改尚未保存。",
        "帳號變更尚未儲存。"
    ),
    (Discard, "Discard", "放弃", "放棄"),
    (Stay, "Stay", "继续编辑", "繼續編輯"),
    (
        DeleteAccountPrefix,
        "Delete account “",
        "删除账号“",
        "刪除帳號「"
    ),
    (DeleteAccountSuffix, "”?", "”？", "」？"),
    (
        DeleteAccountMessage,
        "This does not affect the provider account, but removes its local configuration, credential, and cache.",
        "这不会影响服务商账号，但会删除本地配置、凭据和缓存。",
        "這不會影響服務商帳號，但會刪除本機設定、認證與快取。"
    ),
    (TrafficRemaining, "Remaining", "剩余", "剩餘"),
    (TrafficUsed, "Used", "已用", "已用"),
    (TrafficTotal, "Total", "总量", "總量"),
    (
        TrafficUnavailable,
        "Traffic data unavailable",
        "流量数据不可用",
        "流量資料無法使用"
    ),
    (UsageUnknown, "Usage unknown", "用量未知", "用量未知"),
    (EstimatedReset, "Estimated reset", "预计重置", "預計重設"),
    (LastUpdated, "Last updated", "最后更新", "最後更新"),
    (Status, "Status", "状态", "狀態"),
    (LastSuccess, "Last success", "上次成功", "上次成功"),
    (RecentError, "Recent error", "最近错误", "最近錯誤"),
    (TrafficHistory, "Traffic History", "流量历史", "流量歷史"),
    (
        TrafficHistoryUnavailable,
        "Historical traffic data is not available yet.",
        "暂不提供历史流量数据。",
        "暫不提供歷史流量資料。"
    ),
    (
        NoTrafficData,
        "No traffic data",
        "暂无流量数据",
        "暫無流量資料"
    ),
    (Unknown, "Unknown", "未知", "未知"),
    (
        UnknownResetDate,
        "Unknown reset date",
        "重置日期未知",
        "重設日期未知"
    ),
    (NeverFetched, "Never fetched", "尚未获取", "尚未取得"),
    (Loading, "Loading", "加载中", "載入中"),
    (Failed, "Failed", "失败", "失敗"),
    (Stale, "Stale", "数据已过期", "資料已過期"),
    (OverQuota, "Over quota", "已超出配额", "已超出配額"),
    (Available, "Available", "可用", "可用"),
    (SettingsTitle, "Settings", "设置", "設定"),
    (
        SettingsSaving,
        "Saving changes...",
        "正在保存更改...",
        "正在儲存變更..."
    ),
    (
        SettingsAutomatic,
        "Changes are saved automatically.",
        "更改会自动保存。",
        "變更會自動儲存。"
    ),
    (General, "General", "通用", "一般"),
    (AutoRefresh, "Auto refresh", "自动刷新", "自動重新整理"),
    (
        AutoRefreshDescription,
        "Refresh enabled accounts on their schedule",
        "按计划刷新已启用账号",
        "依排程重新整理已啟用帳號"
    ),
    (
        RefreshInterval,
        "Default refresh interval",
        "默认刷新间隔",
        "預設重新整理間隔"
    ),
    (
        RefreshIntervalDescription,
        "Used by accounts without an override",
        "用于未单独设置间隔的账号",
        "用於未個別設定間隔的帳號"
    ),
    (RequestTimeout, "Request timeout", "请求超时", "要求逾時"),
    (
        RequestTimeoutDescription,
        "Maximum time for a provider request",
        "服务商请求的最长等待时间",
        "服務商要求的最長等待時間"
    ),
    (CloseToTray, "Close to tray", "关闭到托盘", "關閉至系統匣"),
    (
        CloseToTrayDescription,
        "Hide the window instead of exiting",
        "关闭窗口时隐藏而不退出",
        "關閉視窗時隱藏而不結束"
    ),
    (
        StartMinimized,
        "Start minimized",
        "启动后隐藏",
        "啟動後隱藏"
    ),
    (
        StartMinimizedDescription,
        "Keep the main window hidden after launch",
        "启动后保持主窗口隐藏",
        "啟動後保持主視窗隱藏"
    ),
    (Appearance, "Appearance", "外观", "外觀"),
    (Theme, "Theme", "主题", "主題"),
    (
        ThemeDescription,
        "Choose system, light, or dark appearance",
        "选择跟随系统、浅色或深色外观",
        "選擇跟隨系統、淺色或深色外觀"
    ),
    (ThemeSystem, "System", "跟随系统", "跟隨系統"),
    (ThemeLight, "Light", "浅色", "淺色"),
    (ThemeDark, "Dark", "深色", "深色"),
    (TrafficUnit, "Traffic unit", "流量单位", "流量單位"),
    (
        TrafficUnitDescription,
        "Change display formatting without a network request",
        "仅更改显示格式，不发起网络请求",
        "僅變更顯示格式，不發出網路要求"
    ),
    (UnitDecimal, "Decimal GB", "十进制 GB", "十進位 GB"),
    (UnitBinary, "Binary GiB", "二进制 GiB", "二進位 GiB"),
    (Language, "Language", "语言", "語言"),
    (
        LanguageDescription,
        "Change the interface language immediately",
        "立即切换界面语言",
        "立即切換介面語言"
    ),
    (LanguageZhCn, "Simplified Chinese", "简体中文", "簡體中文"),
    (LanguageZhTw, "Traditional Chinese", "繁体中文", "繁體中文"),
    (LanguageEn, "English", "English", "English"),
    (Notifications, "Notifications", "通知", "通知"),
    (
        EnableNotifications,
        "Enable notifications",
        "启用通知",
        "啟用通知"
    ),
    (
        EnableNotificationsDescription,
        "Show traffic and refresh failure alerts",
        "显示流量和刷新失败提醒",
        "顯示流量與重新整理失敗提醒"
    ),
    (
        LowThreshold,
        "Low remaining threshold",
        "低流量阈值",
        "低流量門檻"
    ),
    (
        LowThresholdDescription,
        "Warning level for remaining traffic",
        "剩余流量警告阈值",
        "剩餘流量警告門檻"
    ),
    (
        CriticalThreshold,
        "Critical remaining threshold",
        "严重流量阈值",
        "嚴重流量門檻"
    ),
    (
        CriticalThresholdDescription,
        "Critical level for remaining traffic",
        "剩余流量严重阈值",
        "剩餘流量嚴重門檻"
    ),
    (
        FailureThreshold,
        "Notify after failures",
        "连续失败通知",
        "連續失敗通知"
    ),
    (
        FailureThresholdDescription,
        "Consecutive refresh failures before alerting",
        "达到连续刷新失败次数后提醒",
        "達到連續重新整理失敗次數後提醒"
    ),
    (Startup, "Startup", "启动", "啟動"),
    (
        StartWithWindows,
        "Start with Windows",
        "开机启动",
        "隨 Windows 啟動"
    ),
    (
        StartWithWindowsDescription,
        "Launch QuotaDock for the current user",
        "当前用户登录时启动 QuotaDock",
        "目前使用者登入時啟動 QuotaDock"
    ),
    (MinutesSuffix, "min", "分钟", "分鐘"),
    (SecondsSuffix, "sec", "秒", "秒"),
    (TimesSuffix, "times", "次", "次"),
    (TrayRefreshNow, "Refresh Now", "立即刷新", "立即重新整理"),
    (TrayOpenOverview, "Open Overview", "打开总览", "開啟總覽"),
    (TrayExit, "Exit", "退出", "結束"),
    (
        TrayAutoRefreshDisabled,
        "Automatic Refresh Disabled",
        "自动刷新已关闭",
        "自動重新整理已關閉"
    ),
    (
        TrayResumeAutoRefresh,
        "Resume Automatic Refresh",
        "恢复自动刷新",
        "恢復自動重新整理"
    ),
    (
        TrayPauseAutoRefresh,
        "Pause Automatic Refresh",
        "暂停自动刷新",
        "暫停自動重新整理"
    ),
    (
        TrayDisableStartup,
        "Disable Start with Windows",
        "关闭开机启动",
        "關閉隨 Windows 啟動"
    ),
    (
        TrayEnableStartup,
        "Enable Start with Windows",
        "启用开机启动",
        "啟用隨 Windows 啟動"
    ),
    (
        StatusSaveAccountFirst,
        "Save an account before refreshing",
        "请先保存账号再刷新",
        "請先儲存帳號再重新整理"
    ),
    (
        StatusInvalidSelectedAccount,
        "The selected account is unavailable",
        "所选账号不可用",
        "所選帳號無法使用"
    ),
    (
        StatusTestingConnection,
        "Testing connection...",
        "正在测试连接...",
        "正在測試連線..."
    ),
    (
        StatusDeletingAccount,
        "Deleting account...",
        "正在删除账号...",
        "正在刪除帳號..."
    ),
    (
        StatusUpdatingAccount,
        "Updating account...",
        "正在更新账号...",
        "正在更新帳號..."
    ),
    (
        StatusAutoRefreshDisabled,
        "Automatic refresh is disabled in settings",
        "设置中已关闭自动刷新",
        "設定中已關閉自動重新整理"
    ),
    (
        StatusUpdatingStartup,
        "Updating startup setting...",
        "正在更新启动设置...",
        "正在更新啟動設定..."
    ),
    (
        StatusSavingChanges,
        "Saving changes...",
        "正在保存更改...",
        "正在儲存變更..."
    ),
    (
        StatusRefreshFinished,
        "Refresh finished",
        "刷新完成",
        "重新整理完成"
    ),
    (
        StatusScheduleUpdated,
        "Refresh schedule updated",
        "刷新计划已更新",
        "重新整理排程已更新"
    ),
    (
        StatusAutoRefreshPaused,
        "Automatic refresh paused",
        "自动刷新已暂停",
        "自動重新整理已暫停"
    ),
    (
        StatusAutoRefreshResumed,
        "Automatic refresh resumed",
        "自动刷新已恢复",
        "自動重新整理已恢復"
    ),
    (
        StatusAccountSaved,
        "Account saved",
        "账号已保存",
        "帳號已儲存"
    ),
    (
        StatusAccountDeleted,
        "Account deleted",
        "账号已删除",
        "帳號已刪除"
    ),
    (
        StatusAccountUpdated,
        "Account updated",
        "账号已更新",
        "帳號已更新"
    ),
    (StatusSaved, "Saved", "已保存", "已儲存"),
    (
        StatusConnectionSucceeded,
        "Connection test succeeded",
        "连接测试成功",
        "連線測試成功"
    ),
    (
        StatusConnectionSuccessful,
        "Connection successful",
        "连接成功",
        "連線成功"
    ),
    (
        StatusConnectionFailed,
        "Connection failed",
        "连接失败",
        "連線失敗"
    ),
    (
        ErrorAccountSave,
        "Account save failed",
        "账号保存失败",
        "帳號儲存失敗"
    ),
    (
        ErrorAccountDelete,
        "Account deletion failed",
        "账号删除失败",
        "帳號刪除失敗"
    ),
    (
        ErrorAccountUpdate,
        "Account update failed",
        "账号更新失败",
        "帳號更新失敗"
    ),
    (
        ErrorSettingsSave,
        "Settings save failed",
        "设置保存失败",
        "設定儲存失敗"
    ),
    (
        ErrorStartupSetting,
        "Startup setting failed",
        "启动设置失败",
        "啟動設定失敗"
    ),
    (
        ErrorEditAccount,
        "Unable to edit account",
        "无法编辑账号",
        "無法編輯帳號"
    ),
    (ErrorNumber, "must be a number", "必须是数字", "必須是數字"),
    (ErrorRange, "must be between", "必须介于", "必須介於"),
    (
        ErrorCriticalThreshold,
        "Critical threshold must not exceed the low threshold",
        "严重阈值不能高于低流量阈值",
        "嚴重門檻不能高於低流量門檻"
    ),
    (
        ValidationNameRequired,
        "Account name is required",
        "账号名称不能为空",
        "帳號名稱不能為空"
    ),
    (
        ValidationNameTooLong,
        "Account name is too long",
        "账号名称过长",
        "帳號名稱過長"
    ),
    (
        ValidationUrlRequired,
        "Query URL is required",
        "查询 URL 不能为空",
        "查詢 URL 不能為空"
    ),
    (
        ValidationUrlInvalid,
        "Query URL is invalid",
        "查询 URL 无效",
        "查詢 URL 無效"
    ),
    (
        ValidationUrlScheme,
        "Query URL must use HTTP or HTTPS",
        "查询 URL 必须使用 HTTP 或 HTTPS",
        "查詢 URL 必須使用 HTTP 或 HTTPS"
    ),
    (
        NotificationResetTitle,
        "QuotaDock traffic reset",
        "QuotaDock 流量已重置",
        "QuotaDock 流量已重設"
    ),
    (
        NotificationResetBody,
        "appears to have entered a new traffic cycle.",
        "似乎已进入新的流量周期。",
        "似乎已進入新的流量週期。"
    ),
    (
        NotificationFailureTitle,
        "QuotaDock refresh failed",
        "QuotaDock 刷新失败",
        "QuotaDock 重新整理失敗"
    ),
    (
        NotificationFailureBody,
        "failed to refresh",
        "连续刷新失败",
        "連續重新整理失敗"
    ),
    (
        NotificationNormalTitle,
        "QuotaDock traffic normal",
        "QuotaDock 流量正常",
        "QuotaDock 流量正常"
    ),
    (
        NotificationLowTitle,
        "QuotaDock traffic low",
        "QuotaDock 流量偏低",
        "QuotaDock 流量偏低"
    ),
    (
        NotificationCriticalTitle,
        "QuotaDock traffic critical",
        "QuotaDock 流量严重不足",
        "QuotaDock 流量嚴重不足"
    ),
    (
        NotificationExhaustedTitle,
        "QuotaDock traffic exhausted",
        "QuotaDock 流量已用尽",
        "QuotaDock 流量已用盡"
    ),
    (
        NotificationRemainingBody,
        "has traffic remaining.",
        "剩余流量。",
        "剩餘流量。"
    )
);

pub fn translate(locale: Locale, key: Key) -> &'static str {
    let Some(entry) = ENTRIES.iter().find(|entry| entry.key == key) else {
        return "";
    };
    select_translation(locale, entry.en, entry.zh_cn, entry.zh_tw)
}

fn select_translation(
    locale: Locale,
    en: &'static str,
    zh_cn: &'static str,
    zh_tw: &'static str,
) -> &'static str {
    let localized = match locale {
        Locale::ZhCn => zh_cn,
        Locale::ZhTw => zh_tw,
        Locale::En => en,
    };
    if localized.is_empty() { en } else { localized }
}

pub fn prefixed_error(locale: Locale, key: Key, detail: &str) -> String {
    format!("{}: {detail}", translate(locale, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_supported_locales_have_every_key() {
        for locale in Locale::SUPPORTED {
            for key in ALL_KEYS {
                assert!(
                    !translate(locale, *key).is_empty(),
                    "missing {locale:?} {key:?}"
                );
            }
        }
        assert_eq!(ENTRIES.len(), ALL_KEYS.len());
    }

    #[test]
    fn missing_localized_value_falls_back_to_english() {
        assert_eq!(
            select_translation(Locale::ZhCn, "English", "", "繁體"),
            "English"
        );
    }
}
