# KeySwitch 0.80.0

## Русский

В этом выпуске появились сокращения (расширитель текста) на всех трёх системах, исправление коротких русских опечаток и сдвинутого пробела, а также перевод запятой и точки после английского слова перед русским текстом.

### Файлы выпуска

- `KeySwitch-Setup-0.80.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.80.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.80.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.80.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.80.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.80.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.80.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.80.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.80.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Сокращения (расширитель текста): короткое слово, которое вы задали (например, `;sig`), после пробела, знака препинания, Enter или Tab заменяется нужным текстом, в том числе многострочным, с подстановками `{date}`/`{дата}`, `{date:YYYY-MM-DD}`, `{time}`/`{время}`, `{datetime}`/`{датавремя}` и `{clipboard}`/`{буфер}`. Настройка находится в разделе «Сокращения (расширитель текста)» (вкладка «Обслуживание» на Windows и macOS, «Автокоррекция» на Linux). Сокращение со знаком в начале срабатывает и в другой раскладке (`;sig` как `жышп`), а начинающееся с буквы или цифры — только в начале слова как набрано на экране. В полях паролей, исключённых программах и терминалах (для многострочного текста) сокращения не раскрываются; в Блокноте Windows 11 текст подставляется напрямую без отправки клавиш и трогания буфера обмена.
- Короткие русские опечатки и сдвинутый пробел (при включённом исправлении опечаток): исправляются частые перестановки букв в словах из 2–4 букв (`ен` → `не`, `тчо` → `что`, `елси` → `если`, `блыо` → `было`, `андо` → `надо`, `нме` → `мне`, `иил` → `или`), пропуск одной буквы в 4-буквенных словах (`бдут` → `будут`, `тгда` → `тогда`) и пробел, нажатый на одну букву раньше или позже между русскими словами (`ест ьвремя` → `есть время`, `не твремени` → `нет времени`, `естьв ремя` → `есть время`). Отмена (Undo) возвращает исходный ввод и запоминает его в личном словаре.
- Запятая и точка после английского слова перед русским текстом: знак `?` (клавиша запятой в русской раскладке) сразу после английского слова превращается в `,`, если следующее слово переводится из английской раскладки в строчное русское (`docker? ghbdtn` → `docker, привет`, в том числе через отложенные слова `docker? tot gjnjv` → `docker, еще потом`), а вопрос перед заглавным словом (`docker? Ghbdtn` → `docker? Привет`) и ручное переключение на русский оставляют `?`. Знак `/` после английского слова превращается в `.` перед заглавным переведённым русским словом (`docker/ Ghbdtn` → `docker. Привет`), а пути (`src/ ghbdtn`, `src/main/ Ghbdtn`) и адреса (`https://site.com/ Ghbdtn`) остаются нетронутыми.
- Однобуквенное русское слово, набранное в английской раскладке после латинского термина, больше не остаётся непереведённым, если раньше на той же строке уже есть текст, а ложная ранняя смена на слове со знаком-буквой в конце (`б`, `ю`, `ж`, `э`, `х`, `ъ`) или на слове через дефис аккуратно возвращается в исходную раскладку на пробеле или паузе.

### Если нужно вернуться на 0.79.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.79.0-<архитектура>.exe` со [страницы выпуска 0.79.0](https://github.com/olegius88/keyswitch/releases/tag/v0.79.0).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.79.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.79.0.

### Модель

- Модели те же, что в 0.74.0: контекстная `context-v3-a87b3715a517`, префиксов `prefix-v2-bf3dc28f8567` и намерений `intent-v1-8bccdf50b028`.

## English

This release adds abbreviations (a text expander) across all three systems, short Russian typo and shifted-space fixes, and cross-layout comma and period conversion after an English word before Russian text.

### Release files

- `KeySwitch-Setup-0.80.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.80.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.80.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.80.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.80.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.80.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.80.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.80.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.80.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Abbreviations (a text expander): a short word you choose (such as `;sig`) followed by a space, punctuation, Enter or Tab is replaced with its text, including multiline text and `{date}`, `{date:YYYY-MM-DD}`, `{time}`, `{datetime}` and `{clipboard}` placeholders (also `{дата}`, `{время}`, `{датавремя}`, `{буфер}`). Manage them in settings under «Сокращения (расширитель текста)» (Обслуживание on Windows and macOS, Автокоррекция on Linux). Abbreviations starting with punctuation also match in the other layout (`;sig` as `жышп`), while those starting with a letter or digit match only at a word boundary as typed. Password fields, excluded apps and multiline expansion in terminals are skipped; in Windows 11 Notepad replacement happens directly without synthetic keys or touching the clipboard.
- Short Russian typos and shifted spaces (with typo correction enabled): common 2–4-letter Russian transpositions (`ен` -> `не`, `тчо` -> `что`, `елси` -> `если`, `блыо` -> `было`, `андо` -> `надо`, `нме` -> `мне`, `иил` -> `или`), strict 4-letter missing-letter slips (`бдут` -> `будут`, `тгда` -> `тогда`) and spaces typed one letter too early or too late (`ест ьвремя` -> `есть время`, `не твремени` -> `нет времени`, `естьв ремя` -> `есть время`) are corrected. Undo restores the original input and remembers it in your personal dictionary.
- Cross-layout comma and period after an English word before Russian text: `?` (the Russian comma key in the English layout) right after an English word converts to `,` when the next word converts to lowercase Russian (`docker? ghbdtn` -> `docker, привет`, including across waiting words `docker? tot gjnjv` -> `docker, еще потом`), while questions before a capitalized word (`docker? Ghbdtn` -> `docker? Привет`) and manual switches to Russian keep `?`. `/` after an English word converts to `.` before an uppercase converted Russian word (`docker/ Ghbdtn` -> `docker. Привет`), while paths (`src/ ghbdtn`, `src/main/ Ghbdtn`) and URLs (`https://site.com/ Ghbdtn`) stay intact.
- A single-letter Russian word typed in the English layout after a Latin term is no longer dropped when other words precede it on the same line, and a false early switch on a word ending in a layout-letter punctuation key (`б`, `ю`, `ж`, `э`, `х`, `ъ`) or a hyphenated word settles back cleanly at the boundary or pause.

### Going back to 0.79.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings and install `KeySwitch-Setup-0.79.0-<architecture>.exe` from the [0.79.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.79.0).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.79.0`, then `sudo apt-mark hold keyswitch` so that the system does not update it again.
- Mac: replace the program with the 0.79.0 archive.

### Model

- The models are the ones of 0.74.0: the context model `context-v3-a87b3715a517`, the prefix model `prefix-v2-bf3dc28f8567` and the layout-intent model `intent-v1-8bccdf50b028`.
