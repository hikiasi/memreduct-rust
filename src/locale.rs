//! Localization: embedded English strings plus optional `memreduct.lng` overrides.

use std::sync::Mutex;

use crate::config;
use crate::ids;
use crate::win32;

static CURRENT: Mutex<String> = Mutex::new(String::new());

// Index sections by reference. Decode only requested strings, not 30 hash maps.
const BUILTIN: &str = include_str!(concat!(env!("OUT_DIR"), "/translations.txt"));
fn external() -> &'static str {
    static DATA: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        let Some(path) = std::env::current_exe()
            .ok()
            .map(|p| p.with_file_name("memreduct.lng"))
        else {
            return String::new();
        };
        let Ok(raw) = std::fs::read(path) else {
            return String::new();
        };
        if raw.starts_with(&[255, 254]) {
            String::from_utf16_lossy(
                &raw[2..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| u16::from_le_bytes(*p))
                    .collect::<Vec<_>>(),
            )
        } else {
            String::from_utf8_lossy(&raw).into_owned()
        }
    })
}
fn sections(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.trim_start_matches('\u{feff}')
        .split("\n[")
        .enumerate()
        .filter_map(|(i, s)| if i == 0 { s.strip_prefix('[') } else { Some(s) })
        .filter_map(|s| s.split_once(']'))
        .map(|(name, data)| (name.trim(), data))
}
fn lookup(text: &str, lang: &str, id: u32) -> Option<String> {
    let (_, data) = sections(text).find(|(name, _)| *name == lang)?;
    data.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(k, v)| k.trim().parse::<u32>() == Ok(id) && !v.is_empty())
        .map(|(_, v)| v.to_string())
}
pub fn languages() -> Vec<String> {
    let mut names = sections(BUILTIN)
        .chain(sections(external()))
        .map(|(name, _)| name)
        .filter(|n| !n.eq_ignore_ascii_case("English") && !n.eq_ignore_ascii_case("Russian"))
        .collect::<Vec<_>>();
    names.sort_unstable();
    names.dedup();
    std::iter::once("English")
        .chain(names)
        .map(str::to_owned)
        .collect()
}
pub fn messages() -> [&'static str; 5] {
    let lang = current_language();
    let mut lines = include_str!("messages.txt").lines();
    let row = lines
        .clone()
        .find(|line| line.split('|').next() == Some(&lang))
        .unwrap_or_else(|| lines.next().unwrap());
    let mut values = row.split('|').skip(1);
    std::array::from_fn(|_| values.next().unwrap_or_default())
}
pub fn is_ru() -> bool {
    current_language() == "Русский"
}
pub fn init() {
    let configured = config::get_string("Language", "");
    if !configured.is_empty() {
        reload(&decode_language(&configured));
        return;
    }
    let lang = unsafe { win32::GetUserDefaultUILanguage() };
    let name = match lang {
        0x404 | 0xc04 | 0x1404 => "中文（繁體）",
        0x416 => "Português do Brasil",
        0x241a | 0xc1a => "Српски (ћирилица)",
        _ => match lang & 0x3ff {
            1 => "العربية",
            2 => "Български",
            3 => "Català",
            4 => "中文（简体）",
            5 => "Čeština",
            7 => "Deutsch",
            10 => "Español",
            12 => "Français",
            13 => "עברית",
            14 => "Magyar",
            16 => "Italiano",
            17 => "日本語",
            18 => "한국어",
            19 => "Nederlands",
            21 => "Polski",
            22 => "Português",
            24 => "Română",
            25 => "Русский",
            26 => "Srpski (latinica)",
            27 => "Slovenčina",
            29 => "Svenska",
            31 => "Türkçe",
            33 => "Bahasa Indonesia",
            34 => "Українська",
            41 => "فارسی",
            42 => "Tiếng Việt",
            63 => "Қазақша",
            _ => "English",
        },
    };
    reload(name);
}
// Windows profile files may be ANSI. Keep names outside the system code page lossless.
pub fn store_language(name: &str) {
    let value = if name.is_ascii() {
        name.to_owned()
    } else {
        format!(
            "utf8-{}",
            name.as_bytes()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        )
    };
    config::set_string("Language", &value);
}
fn decode_language(value: &str) -> String {
    if let Some(hex) = value.strip_prefix("utf8-") {
        if hex.is_ascii() && hex.len() % 2 == 0 {
            let raw = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                .collect::<Result<Vec<_>, _>>();
            if let Ok(bytes) = raw {
                if let Ok(name) = String::from_utf8(bytes) {
                    return name;
                }
            }
        }
    }
    value.to_owned()
}
pub fn extras() -> [&'static str; 5] {
    match current_language().as_str() {
        "Русский" => [
            "Готово",
            "Очистка…",
            "Сбросить",
            "Свой цвет темы",
            "Не спрашивать",
        ],
        "العربية" => ["جاهز", "تنظيف…", "إعادة ضبط", "لون مخصص", "لا تسأل مجدداً"],
        "Български" => [
            "Готово",
            "Чистене…",
            "Нулиране",
            "Цвят на темата",
            "Без въпроси",
        ],
        "Català" => [
            "A punt",
            "Netejant…",
            "Restableix",
            "Color del tema",
            "No ho tornis a preguntar",
        ],
        "中文（简体）" => ["就绪", "清理中…", "重置", "自定义主题颜色", "不再询问"],
        "中文（繁體）" => ["就緒", "清理中…", "重設", "自訂主題色彩", "不再詢問"],
        "Čeština" => [
            "Připraveno",
            "Čistím…",
            "Obnovit",
            "Barva motivu",
            "Příště se neptat",
        ],
        "Nederlands" => [
            "Gereed",
            "Bezig…",
            "Herstellen",
            "Themakleur",
            "Niet meer vragen",
        ],
        "Français" => [
            "Prêt",
            "Nettoyage…",
            "Réinitialiser",
            "Couleur du thème",
            "Ne plus demander",
        ],
        "Deutsch" => [
            "Bereit",
            "Bereinigen…",
            "Zurücksetzen",
            "Akzentfarbe",
            "Nicht mehr fragen",
        ],
        "עברית" => ["מוכן", "מנקה…", "איפוס", "צבע ערכת נושא", "לא לשאול שוב"],
        "Magyar" => [
            "Kész",
            "Tisztítás…",
            "Visszaállítás",
            "Téma színe",
            "Ne kérdezze újra",
        ],
        "Bahasa Indonesia" => [
            "Siap",
            "Memproses…",
            "Atur ulang",
            "Warna tema",
            "Jangan tanya lagi",
        ],
        "Italiano" => [
            "Pronto",
            "Pulizia…",
            "Ripristina",
            "Colore del tema",
            "Non chiedere più",
        ],
        "日本語" => [
            "準備完了",
            "解放中…",
            "リセット",
            "テーマの色",
            "次回から確認しない",
        ],
        "Қазақша" => [
            "Дайын",
            "Тазалау…",
            "Қалпына келтіру",
            "Тақырып түсі",
            "Қайта сұрамау",
        ],
        "한국어" => [
            "준비 완료",
            "정리 중…",
            "초기화",
            "테마 색상",
            "다시 묻지 않기",
        ],
        "فارسی" => ["آماده", "پاک‌سازی…", "بازنشانی", "رنگ پوسته", "دوباره نپرس"],
        "Polski" => [
            "Gotowe",
            "Czyszczenie…",
            "Przywróć",
            "Kolor motywu",
            "Nie pytaj ponownie",
        ],
        "Português" | "Português do Brasil" => [
            "Pronto",
            "A limpar…",
            "Restaurar",
            "Cor do tema",
            "Não perguntar mais",
        ],
        "Română" => [
            "Gata",
            "Curățare…",
            "Resetare",
            "Culoarea temei",
            "Nu mai întreba",
        ],
        "Српски (ћирилица)" => [
            "Спремно",
            "Чишћење…",
            "Врати",
            "Боја теме",
            "Не питај поново",
        ],
        "Srpski (latinica)" => [
            "Spremno",
            "Čišćenje…",
            "Vrati",
            "Boja teme",
            "Ne pitaj ponovo",
        ],
        "Slovenčina" => [
            "Pripravené",
            "Čistím…",
            "Obnoviť",
            "Farba motívu",
            "Viac sa nepýtať",
        ],
        "Español" => [
            "Listo",
            "Limpiando…",
            "Restablecer",
            "Color del tema",
            "No volver a preguntar",
        ],
        "Svenska" => [
            "Klar",
            "Rensar…",
            "Återställ",
            "Temafärg",
            "Fråga inte igen",
        ],
        "Türkçe" => [
            "Hazır",
            "Temizleme…",
            "Sıfırla",
            "Tema rengi",
            "Tekrar sorma",
        ],
        "Українська" => [
            "Готово",
            "Очищення…",
            "Скинути",
            "Колір теми",
            "Більше не питати",
        ],
        "Tiếng Việt" => [
            "Sẵn sàng",
            "Đang dọn…",
            "Đặt lại",
            "Màu chủ đề",
            "Không hỏi lại",
        ],
        _ => [
            "Ready",
            "Cleaning…",
            "Reset",
            "Custom theme color",
            "Do not ask again",
        ],
    }
}
pub fn reload(language: &str) {
    STRINGS.with(|c| c.borrow_mut().clear());
    if let Ok(mut current) = CURRENT.lock() {
        *current = if language.eq_ignore_ascii_case("Russian") {
            "Русский".into()
        } else {
            language.trim().to_owned()
        };
    }
}

pub fn current_language() -> String {
    CURRENT.lock().map(|s| s.clone()).unwrap_or_default()
}

// Look up a localized string, falling back to the embedded English value.
thread_local! { static STRINGS:std::cell::RefCell<std::collections::HashMap<u32,String>>=Default::default(); }
pub fn get_string(id: u32) -> String {
    STRINGS.with(|cache| {
        cache
            .borrow_mut()
            .entry(id)
            .or_insert_with(|| load_string(id))
            .clone()
    })
}
fn load_string(id: u32) -> String {
    let language = current_language();
    if id == ids::IDS_SKIPUACWARNING_CHK {
        return messages()[0].into();
    }
    if let Some(value) = lookup(external(), &language, id) {
        return value;
    }
    if language == "Русский" {
        return russian(id).into();
    }
    builtin(&language, id)
}
fn builtin(language: &str, id: u32) -> String {
    if language == "Tiếng Việt" && (18..=20).contains(&id) {
        return ["Bộ nhớ vật lý", "Tệp hoán trang", "Bộ nhớ đệm hệ thống"][(id - 18) as usize]
            .into();
    }
    lookup(BUILTIN, language, id).unwrap_or_else(|| embedded(id).to_owned())
}
#[test]
fn shipped_translations() {
    let rows = include_str!("messages.txt").lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 31);
    assert_eq!(sections(BUILTIN).count(), 30);
    for (name, _) in sections(BUILTIN) {
        assert!(
            rows.iter()
                .any(|r| r.split('|').next() == Some(name) && r.split('|').count() == 6),
            "{name}"
        );
        for id in [
            ids::IDS_CLEAN,
            ids::IDS_GROUP_1,
            ids::IDS_ITEM_2,
            ids::IDS_SETTINGS,
        ] {
            assert!(!builtin(name, id).is_empty());
        }
    }
}
pub fn embedded(id: u32) -> &'static str {
    match id {
        ids::IDS_UPDATE_NO => "No updates available.",
        ids::IDS_UPDATE_YES => "Update available, download and install them?",
        ids::IDS_UPDATE_DOWNLOAD => "Downloading update...",
        ids::IDS_UPDATE_DONE => "Downloading update finished.",
        ids::IDS_UPDATE_ERROR => "Update server connection error.",
        ids::IDS_UPDATE_INIT => "Checking for new releases...",
        ids::IDS_UPDATE_INSTALL => "Update available, do you want to install them?",
        ids::IDS_FILE => "File",
        ids::IDS_VIEW => "View",
        ids::IDS_SETTINGS => "Settings",
        ids::IDS_EXIT => "Exit",
        ids::IDS_LANGUAGE => "Language",
        ids::IDS_HELP => "Help",
        ids::IDS_CHECKUPDATES => "Check for updates",
        ids::IDS_ABOUT => "About",
        ids::IDS_DONATE => "Give thanks!",
        ids::IDS_TRAY_SHOW => "Show/Hide",
        ids::IDS_TRAY_DISABLE => "Disable",
        ids::IDS_TRAY_POPUP_1 => "Clean areas",
        ids::IDS_TRAY_POPUP_2 => "Clean when above",
        ids::IDS_TRAY_POPUP_3 => "Clean every",
        ids::IDS_CLEAN => "Clean memory",
        ids::IDS_GROUP_1 => "Physical memory",
        ids::IDS_GROUP_2 => "Pagefile",
        ids::IDS_GROUP_3 => "System working set",
        ids::IDS_ITEM_1 => "Usage",
        ids::IDS_ITEM_2 => "Available",
        ids::IDS_ITEM_3 => "Total available",
        ids::IDS_SETTINGS_GENERAL => "General",
        ids::IDS_SETTINGS_MEMORY => "Memory cleaning",
        ids::IDS_SETTINGS_APPEARANCE => "Appearance",
        ids::IDS_SETTINGS_TRAY => "Tray icon",
        ids::IDS_CLOSE => "Close",
        ids::IDS_TITLE_1 => "General configuration",
        ids::IDS_TITLE_2 => "Language",
        ids::IDS_TITLE_3 => "Memory regions to be cleaned",
        ids::IDS_TITLE_4 => "Memory management",
        ids::IDS_TITLE_5 => "Hotkeys (global)",
        ids::IDS_TITLE_6 => "Style",
        ids::IDS_TITLE_7 => "Color indication",
        ids::IDS_TITLE_8 => "Mouse control",
        ids::IDS_TITLE_9 => "Balloon tips",
        ids::IDS_ALWAYSONTOP_CHK => "Always on top",
        ids::IDS_LOADONSTARTUP_CHK => "Load on system startup",
        ids::IDS_STARTMINIMIZED_CHK => "Start minimized",
        ids::IDS_REDUCTCONFIRMATION_CHK => "Confirm memory cleaning start",
        ids::IDS_SKIPUACWARNING_CHK => "Skip \"User Account Control\" prompt warning",
        ids::IDS_CHECKUPDATES_CHK => "Periodically check for updates (recommended)",
        ids::IDS_LANGUAGE_HINT => "Select language:",
        ids::IDS_AUTOREDUCTENABLE_CHK => "Clean when above: (%)",
        ids::IDS_AUTOREDUCTINTERVALENABLE_CHK => "Clean every: (min.)",
        ids::IDS_HOTKEY_CLEAN_CHK => "Clean memory:",
        ids::IDS_TRAYUSETRANSPARENCY_CHK => "Use transparent background",
        ids::IDS_TRAYSHOWBORDER_CHK => "Show border",
        ids::IDS_TRAYROUNDCORNERS_CHK => "Round corners",
        ids::IDS_TRAYCHANGEBG_CHK => "Change background color (instead text and border)",
        ids::IDS_TRAYUSEANTIALIASING_CHK => "Use antialiasing",
        ids::IDS_FONT_HINT => "Font:",
        ids::IDS_COLOR_TEXT_HINT => "Text color",
        ids::IDS_COLOR_BACKGROUND_HINT => "Background color",
        ids::IDS_COLOR_WARNING_HINT => "\"Warning level\" color",
        ids::IDS_COLOR_DANGER_HINT => "\"Danger level\" color",
        ids::IDS_TRAYLEVELWARNING_HINT => "\"Warning level\" started at: (%)",
        ids::IDS_TRAYLEVELDANGER_HINT => "\"Danger level\" started at: (%)",
        ids::IDS_TRAYACTIONSC_HINT => "Single click:",
        ids::IDS_TRAYACTIONMC_HINT => "Middle click:",
        ids::IDS_TRAY_ACTION_1 => "Show/Hide",
        ids::IDS_TRAY_ACTION_2 => "Clean memory",
        ids::IDS_TRAY_ACTION_3 => "Open task manager",
        ids::IDS_SHOW_CLEAN_RESULT_CHK => "Show memory cleaning results",
        ids::IDS_QUESTION_RESET=>"Reset application settings?",
        ids::IDS_QUESTION => "Are you sure you want to clean the memory?",
        ids::IDS_QUESTION_WARNING => "Switching-on \"Standby list\" and \"Modified page list\" may freeze your computer for almost a minute or so, are you sure to enable this option?",
        ids::IDS_STATUS_CLEANED => "Memory was released with %s result.",
        ids::IDS_STATUS_NOPRIVILEGES => "Required administrator privileges, please run program as administrator!",
        ids::IDS_NOTIFICATIONSOUND_CHK => "Enable notifications sound",
        ids::IDS_TITLE_ADVANCED => "Advanced",
        ids::IDS_USEDARKTHEME => "Use dark theme",
        ids::IDS_ALLOWSTANDBYLISTCLEANUP_CHK => "Auto-clean standby and modified pages",
        ids::IDS_LOGRESULTS_CHK => "Log cleaning results into a debug log",
        ids::IDS_MEMREGION_WORKINGSET => "Working set",
        ids::IDS_MEMREGION_SYSTEMFILECACHE => "System file cache",
        ids::IDS_MEMREGION_MODIFIEDFILECACHE => "Modified file cache",
        ids::IDS_MEMREGION_MODIFIEDLIST => "Modified page list",
        ids::IDS_MEMREGION_STANDBYLIST => "Standby list",
        ids::IDS_MEMREGION_STANDBYLISTPRIORITY0 => "Standby list (without priority)",
        ids::IDS_MEMREGION_REGISTRYCACHE => "Registry cache",
        ids::IDS_MEMREGION_COMBINEMEMORYLISTS => "Combine memory lists",
        _ => "",
    }
}

/// Embedded Russian strings, matching the major labels of the original
/// Russian language pack (visible in the reference UI).
pub fn russian(id: u32) -> &'static str {
    match id {
        ids::IDS_UPDATE_NO => "Обновлений нет.",
        ids::IDS_UPDATE_YES => "Доступно обновление, скачать и установить?",
        ids::IDS_UPDATE_DOWNLOAD => "Загрузка обновления...",
        ids::IDS_UPDATE_DONE => "Загрузка обновления завершена.",
        ids::IDS_UPDATE_ERROR => "Ошибка соединения с сервером обновлений.",
        ids::IDS_UPDATE_INIT => "Проверка новых версий...",
        ids::IDS_UPDATE_INSTALL => "Доступно обновление, установить?",
        ids::IDS_FILE => "Файл",
        ids::IDS_VIEW => "Вид",
        ids::IDS_SETTINGS => "Настройки",
        ids::IDS_EXIT => "Выход",
        ids::IDS_LANGUAGE => "Язык",
        ids::IDS_HELP => "Помощь",
        ids::IDS_CHECKUPDATES => "Проверить обновления",
        ids::IDS_ABOUT => "О программе",
        ids::IDS_DONATE => "Поддержать!",
        ids::IDS_TRAY_SHOW => "Показать/Скрыть",
        ids::IDS_TRAY_DISABLE => "Отключить",
        ids::IDS_TRAY_POPUP_1 => "Очищаемые области",
        ids::IDS_TRAY_POPUP_2 => "Очищать при выше",
        ids::IDS_TRAY_POPUP_3 => "Очищать каждые",
        ids::IDS_CLEAN => "Очистить память",
        ids::IDS_GROUP_1 => "Физическая память",
        ids::IDS_GROUP_2 => "Файл подкачки",
        ids::IDS_GROUP_3 => "Системный кэш",
        ids::IDS_ITEM_1 => "Используется",
        ids::IDS_ITEM_2 => "Доступно",
        ids::IDS_ITEM_3 => "Всего доступно",
        ids::IDS_SETTINGS_GENERAL => "Общие",
        ids::IDS_SETTINGS_MEMORY => "Очистка памяти",
        ids::IDS_SETTINGS_APPEARANCE => "Внешний вид",
        ids::IDS_SETTINGS_TRAY => "Значок в трее",
        ids::IDS_CLOSE => "Закрыть",
        ids::IDS_TITLE_1 => "Общие настройки",
        ids::IDS_TITLE_2 => "Язык",
        ids::IDS_TITLE_3 => "Очищаемые области памяти",
        ids::IDS_TITLE_4 => "Управление памятью",
        ids::IDS_TITLE_5 => "Горячие клавиши (глобальные)",
        ids::IDS_TITLE_6 => "Стиль",
        ids::IDS_TITLE_7 => "Цветовая индикация",
        ids::IDS_TITLE_8 => "Управление мышью",
        ids::IDS_TITLE_9 => "Всплывающие подсказки",
        ids::IDS_ALWAYSONTOP_CHK => "Поверх всех окон",
        ids::IDS_LOADONSTARTUP_CHK => "Загружать при старте системы",
        ids::IDS_STARTMINIMIZED_CHK => "Запускать свернутым",
        ids::IDS_REDUCTCONFIRMATION_CHK => "Подтверждать начало очистки памяти",
        ids::IDS_SKIPUACWARNING_CHK => "Пропускать предупреждение «Контроль учётных записей»",
        ids::IDS_CHECKUPDATES_CHK => "Периодически проверять обновления (рекомендуется)",
        ids::IDS_LANGUAGE_HINT => "Выберите язык:",
        ids::IDS_AUTOREDUCTENABLE_CHK => "Порог загрузки памяти, %",
        ids::IDS_AUTOREDUCTINTERVALENABLE_CHK => "Интервал очистки, мин",
        ids::IDS_HOTKEY_CLEAN_CHK => "Очистка памяти:",
        ids::IDS_TRAYUSETRANSPARENCY_CHK => "Прозрачный фон",
        ids::IDS_TRAYSHOWBORDER_CHK => "Показывать рамку",
        ids::IDS_TRAYROUNDCORNERS_CHK => "Скруглённые углы",
        ids::IDS_TRAYCHANGEBG_CHK => "Менять цвет фона (вместо текста и рамки)",
        ids::IDS_TRAYUSEANTIALIASING_CHK => "Использовать сглаживание",
        ids::IDS_FONT_HINT => "Шрифт:",
        ids::IDS_COLOR_TEXT_HINT => "Цвет текста",
        ids::IDS_COLOR_BACKGROUND_HINT => "Цвет фона",
        ids::IDS_COLOR_WARNING_HINT => "Цвет «предупреждения»",
        ids::IDS_COLOR_DANGER_HINT => "Цвет «опасности»",
        ids::IDS_TRAYLEVELWARNING_HINT => "«Предупреждение» при: (%)",
        ids::IDS_TRAYLEVELDANGER_HINT => "«Опасность» при: (%)",
        ids::IDS_TRAYACTIONSC_HINT => "Одинарный клик:",
        ids::IDS_TRAYACTIONMC_HINT => "Средний клик:",
        ids::IDS_TRAY_ACTION_1 => "Показать/Скрыть",
        ids::IDS_TRAY_ACTION_2 => "Очистить память",
        ids::IDS_TRAY_ACTION_3 => "Открыть диспетчер задач",
        ids::IDS_SHOW_CLEAN_RESULT_CHK => "Показывать результаты очистки",
        ids::IDS_QUESTION_RESET=>"Сбросить настройки приложения?",
        ids::IDS_QUESTION => "Вы уверены, что хотите очистить память?",
        ids::IDS_QUESTION_WARNING => "Включение «Списка standby» и «Списка изменённых страниц» может заморозить компьютер примерно на минуту. Вы уверены, что хотите включить эту опцию?",
        ids::IDS_STATUS_CLEANED => "Память освобождена с результатом %s.",
        ids::IDS_STATUS_NOPRIVILEGES => "Требуются права администратора, запустите программу от имени администратора!",
        ids::IDS_NOTIFICATIONSOUND_CHK => "Включить звук уведомлений",
        ids::IDS_TITLE_ADVANCED => "Дополнительно",
        ids::IDS_USEDARKTHEME => "Тёмная тема",
        ids::IDS_ALLOWSTANDBYLISTCLEANUP_CHK => "Автоочистка резервных и изменённых страниц",
        ids::IDS_LOGRESULTS_CHK => "Записывать результаты очистки в отладочный лог",
        ids::IDS_MEMREGION_WORKINGSET => "Рабочий набор",
        ids::IDS_MEMREGION_SYSTEMFILECACHE => "Системный файловый кэш",
        ids::IDS_MEMREGION_MODIFIEDFILECACHE => "Изменённый файловый кэш",
        ids::IDS_MEMREGION_MODIFIEDLIST => "Список изменённых страниц",
        ids::IDS_MEMREGION_STANDBYLIST => "Список standby",
        ids::IDS_MEMREGION_STANDBYLISTPRIORITY0 => "Список standby (без приоритета)",
        ids::IDS_MEMREGION_REGISTRYCACHE => "Кэш реестра",
        ids::IDS_MEMREGION_COMBINEMEMORYLISTS => "Объединение списков памяти",
        _ => embedded(id),
    }
}
