<p align="center"><img src="src/res/memreduct.svg" width="82" alt=""></p>
<h1 align="center">Mem Reduct Rust</h1>
<p align="center">Мониторинг и очистка памяти для Windows 10 и 11 · x64</p>
<p align="center">
  <a href="https://github.com/hikiasi/memreduct-rust/releases/latest"><img alt="version" src="https://img.shields.io/github/v/release/hikiasi/memreduct-rust?style=flat-square&amp;label=version&amp;color=35be9b"></a>
  <a href="https://github.com/hikiasi/memreduct-rust/releases"><img alt="downloads" src="https://img.shields.io/github/downloads/hikiasi/memreduct-rust/total?style=flat-square&amp;label=downloads&amp;color=3789db"></a>
  <a href="https://github.com/hikiasi/memreduct-rust/issues"><img alt="issues" src="https://img.shields.io/github/issues/hikiasi/memreduct-rust?style=flat-square&amp;label=issues&amp;color=db8a39"></a>
  <a href="https://github.com/hikiasi/memreduct-rust/graphs/contributors"><img alt="contributors" src="https://img.shields.io/github/contributors/hikiasi/memreduct-rust?style=flat-square&amp;label=contributors&amp;color=9676df"></a>
  <a href="https://github.com/hikiasi/memreduct-rust/blob/master/LICENSE"><img alt="license" src="https://img.shields.io/github/license/hikiasi/memreduct-rust?style=flat-square&amp;label=license&amp;color=64748b"></a>
</p>
<p align="center"><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="https://github.com/hikiasi/memreduct-rust/releases/latest">Скачать</a> · <a href="#screens">Скриншоты</a> · <a href="#performance">Замеры</a></p>

<p align="center"><img src="docs/screenshots/ru/main.png" width="45%" alt="Тёмная тема"> <img src="docs/screenshots/ru/light.png" width="45%" alt="Светлая тема"></p>

[hikiasi](https://github.com/hikiasi) переписал [Mem Reduct от Henry++](https://github.com/henrypp/memreduct) на Rust. В этом независимом форке сохранён выбор областей памяти, добавлены быстрый режим, нативный интерфейс Win32 и настраиваемые темы. Доступен 31 язык. Отдельная среда выполнения не нужна.

## Установка и управление

1. Откройте [последний релиз](https://github.com/hikiasi/memreduct-rust/releases/latest). **setup.exe** устанавливает приложение для текущего пользователя. **bin.7z** содержит переносную версию. Архив PDB нужен для отладки.
2. Для переносного режима распакуйте весь архив в доступную для записи папку. Оставьте `portable.dat` рядом с `memreduct.exe`, чтобы настройки хранились там же.
3. Программа показывает физическую память, файл подкачки и системный кэш. Для очистки Windows запросит права администратора. Запрос можно перенести на запуск программы.

| Управление | Действие |
|---|---|
| Enter | Очистить выбранные области |
| Ctrl + Enter | Запустить быструю очистку из четырёх операций |
| F2 | Настроить порог, интервал, глобальную клавишу, значок и цвета |
| F10 | Открыть меню |
| Esc, Alt + F4 или × | Скрыть окно в трее |
| Меню → Выход | Остановить мониторинг и закрыть программу |

Значок в трее показывает загрузку ОЗУ. По умолчанию левый клик показывает или скрывает окно, средний запускает очистку, правый открывает меню. Не стоит одновременно включать автоочистку в двух программах.

Windows использует свободную память для кэширования. После очистки рабочих наборов приложениям иногда приходится повторно читать данные с диска. Полная очистка включает сброс кэша томов и изменённых страниц и может временно замедлить систему. Рост свободной памяти сам по себе не доказывает ускорение.

<a id="performance"></a>

## Зачем понадобилась версия на Rust

Цель переписывания — сохранить отзывчивость окна во время системных операций. Очистка выполняется в отдельном потоке и передаёт прогресс в окно. Повторный клик не запустит вторую задачу одновременно. Программа переиспользует буфер отрисовки, кэширует настройки мониторинга и загружает переводы по запросу. Интерфейс работает без браузерного движка.

В двух обычных прогонах только объединение одинаковых страниц заняло **1288 и 1238 мс**. Быстрый режим пропускает этот шаг. Он очищает рабочие наборы, системный файловый кэш, резервные страницы нулевого приоритета и кэш реестра. Выбор областей обычной очистки сохраняется.

| Локальная сборка x64 | Прогон 1 | Прогон 2 |
|---|---:|---:|
| Обычная очистка, пять областей | 2269 мс | 1419 мс |
| Быстрая очистка, четыре области | 232 мс | 276 мс |

Все 18 операций завершились успешно. Максимальное время ответа окна среди 273 проверок составило **4,19 мс**. После серии частная память Rust составила **2,25 МиБ**, у установленного оригинала — **3,98 МиБ**. Рабочий набор Rust оказался больше (3,62 против 0,84 МиБ). За время оптимизации размер GNU-сборки Rust уменьшился с 1 063 725 до 629 760 байт. EXE оригинала занимал 396 288 байт.

Предрелизные замеры выполнены на одном компьютере с меняющимся состоянием кэша. Оригинал простаивал, условия различались, а релиз собран через MSVC. Скорость очистки оригинала в этом тесте не измеряли.

<a id="screens"></a>

## Скриншоты

<table>
<tr><td width="50%"><strong>Общие</strong><br><img src="docs/screenshots/ru/general.png" width="100%" alt="Общие"></td><td width="50%"><strong>Очистка памяти</strong><br><img src="docs/screenshots/ru/memory.png" width="100%" alt="Очистка памяти"></td></tr>
<tr><td width="50%"><strong>Вид значка</strong><br><img src="docs/screenshots/ru/appearance.png" width="100%" alt="Вид значка"></td><td width="50%"><strong>Действия в трее</strong><br><img src="docs/screenshots/ru/tray.png" width="100%" alt="Действия в трее"></td></tr>
<tr><td width="50%"><strong>Темы</strong><br><img src="docs/screenshots/ru/themes.png" width="100%" alt="Темы"></td><td width="50%"><strong>Подтверждение</strong><br><img src="docs/screenshots/ru/confirm.png" width="100%" alt="Подтверждение"></td></tr>
</table>

## Обновления и проверка файлов

**Проверить обновления** открывает страницу последнего релиза форка. Периодическая проверка включается отдельно и предлагает открыть новую версию. Установка выполняется вручную.

Перед импортом [открытого ключа](releases/hikiasi.asc) сверьте отпечаток ниже. Команды для GnuPG выполняются в папке загрузки. Отдельная подпись OpenPGP отличается от подписи Windows Authenticode.

`8EDA487FB2E57F986FAA8B4EB4DBCC06BAAA3EE7`

```powershell
gpg --show-keys --fingerprint hikiasi.asc
gpg --import hikiasi.asc
gpg --verify memreduct-3.5.3-setup.exe.sig memreduct-3.5.3-setup.exe
Get-FileHash memreduct-3.5.3-setup.exe -Algorithm SHA256
```

## Сборка из исходников

```powershell
cargo test --locked --all-targets
cargo build --locked --release
```

Для сборки нужны Rust MSVC x64 (stable), Visual Studio C++ Build Tools и Windows SDK. Для упаковки установите 7-Zip и Inno Setup 6, затем запустите `./scripts/package.ps1` в PowerShell 7. В [сообщении об ошибке](https://github.com/hikiasi/memreduct-rust/issues/new/choose) укажите версии Windows и программы, а также выбранные области очистки.

## Авторы и лицензия

Автор оригинального **Mem Reduct** © 2011–2026 — [Henry++](https://github.com/henrypp/memreduct). Переписал программу на Rust и создал новый значок [hikiasi](https://github.com/hikiasi). Спасибо переводчикам и участникам оригинального проекта. Лицензия — [GNU GPL v3](LICENSE).
