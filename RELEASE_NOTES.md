# KeySwitch 0.78.0

## Русский

В этом выпуске KeySwitch переводит однобуквенные слова после имён через дефис и перед Enter, исправляет клавиатуры, которые под Wayland сообщают о себе и как мышь, исправляет слова в поле имени файла в диалогах Windows и позволяет поставить свой звук исправления; в Windows 11 за окном настроек может быть Mica или стекло.

### Файлы выпуска

- `KeySwitch-Setup-0.78.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.78.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.78.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.78.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.78.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.78.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.78.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.78.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.78.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Русское слово из одной буквы, набранное в английской раскладке сразу после имени из слов через дефис, переводится: `docker-compose d pm2` становится `docker-compose в pm2`, так же `с`, `к` и `и`. Раньше модель читала такое имя как латинское слово, которого никто не пишет, сомневалась и оставляла букву как набрана. Теперь за имя говорит его часть рядом с буквой (`compose`), а буквы, которые вместе дают известное слово, по-прежнему читаются одним словом (`front-end` как `frontend`). Буквы английского текста после такого имени остаются как набраны.
- В Windows, macOS и под Wayland слово из одной буквы, которое ждёт следующего слова, решается вместе с ним и тогда, когда сообщение отправлено Enter сразу после этого слова, как на пробеле: `nats b redis` с Enter уходит как `nats и redis`, а раньше уходило с `b`. Enter ждёт исправления и уходит один раз. В X11 Enter сразу доходит до программы, и буква перед ним, как и раньше, остаётся как набрана.
- Windows 11: за окном настроек может быть Mica или стекло (Acrylic). Новая настройка «Фон окна» на странице «Внешний вид и система» предлагает «Сплошной» (по умолчанию, окно как раньше), «Mica» и «Стекло (Acrylic)». С материалом его принимают боковая панель и фон страниц, а карточки с настройками остаются непрозрачными, и их элементы читаются как раньше. Настройка есть начиная с Windows 11 22H2 (сборка 22621). Пока в параметрах Windows выключены эффекты прозрачности или включена контрастная тема, окно остаётся со сплошным фоном и меняется, как только эти параметры меняются; окно не на переднем плане показывает материал простым цветом, как Windows рисует его для любого окна.
- Wayland: клавиатура, которая сообщает о себе и как мышь (например, Logitech MX Keys на приёмнике Unifying или Bolt или клавиатура с трекпойнтом), исправляется как любая другая. KeySwitch принимал такую клавиатуру за мышь и пропускал её клавиши: не работали ни исправления, ни переключение раскладки Shift. Теперь её клавиши идут через KeySwitch, а движения указателя, колесо и кнопки — через второе виртуальное устройство, KeySwitch Virtual Pointer. Настройки указателя, которые рабочий стол хранит для каждого устройства, для такой клавиатуры относятся к этому устройству.
- Windows: в поле имени файла в диалоге, например «Сохранить как» в Блокноте Windows 11, слово в неверной раскладке исправляется, а нажатие Shift переключает раскладку. KeySwitch просил сменить раскладку окно диалога, а этот диалог такую просьбу отбрасывает: исправление не удавалось с сообщением «Приложение Notepad не подтвердило смену раскладки», а Shift ничего не делал. Теперь раскладку просят у поля с фокусом, у которого её просит и сама Windows, когда раскладку меняют её клавишами; окно, чьё поле не приняло раскладку за 80 мс, просят само, один раз.
- Звук исправления слышен в KDE Plasma под Wayland, где его не было, и на любой системе вместо него можно поставить свой звуковой файл: «Звуковой файл» в настройках, с кнопкой, которая выбирает файл, и кнопкой, которая сразу его проигрывает и говорит, почему файл не прозвучал. Linux играет файл через `pw-play`, `paplay` или libcanberra, Windows — через `PlaySound`, macOS — через `NSSound`. Windows играет только WAV, поэтому файл другого вида, путь без диска или путь длиннее 255 знаков отклоняется с причиной ещё до проигрывания. Файл длиннее пяти секунд останавливается через пять, а новое исправление останавливает звук предыдущего. Без выбранного файла X11, как и раньше, подаёт сигнал рабочего стола; под Wayland KeySwitch играет сигнал звуковой темы, или звуковой файл системы, или свой короткий тон, так что GNOME под Wayland, где вместо звука настроена вспышка окна, теперь даёт звук.

### Если нужно вернуться на 0.77.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.77.0-<архитектура>.exe` со [страницы выпуска 0.77.0](https://github.com/olegius88/keyswitch/releases/tag/v0.77.0).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.77.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.77.0.

### Модель

- Модели те же, что в 0.74.0: контекстная `context-v3-a87b3715a517`, префиксов `prefix-v2-bf3dc28f8567` и намерений `intent-v1-8bccdf50b028`. Об имени через дефис перед одиночной буквой контекстная модель теперь получает часть после последнего дефиса.

## English

In this release KeySwitch converts one-letter words after names joined by hyphens and before Enter, corrects keyboards that also report a mouse under Wayland, corrects words in the file name field of Windows dialogs and lets a sound file of one's own stand in for the correction sound; on Windows 11 the settings window can have Mica or glass behind it.

### Release files

- `KeySwitch-Setup-0.78.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.78.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.78.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.78.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.78.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.78.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.78.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.78.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.78.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A Russian word of one letter typed in the English layout right after a name of words joined by hyphens is converted: `docker-compose d pm2` becomes `docker-compose в pm2`, and so do `с`, `к` and `и` there. The model read such a name as a Latin word nobody writes, and after such a word it kept the letter, unsure. Now the part of the name next to the letter speaks for it (`compose`), while letters that make a known word together still count as one word (`front-end` as `frontend`). Letters of English text after such a name stay as typed.
- On Windows, macOS and Wayland a one-letter word that waits for its next word is decided with that word also when the message is sent with Enter right after it, as at a space: `nats b redis` sent with Enter goes out as `nats и redis`, where `b` went out before. Enter waits for the correction and goes on once. Under X11 Enter reaches the program at once, and a letter before it stays as typed, as before.
- Windows 11: the settings window can have Mica or glass (Acrylic) behind it. The new setting «Фон окна» (window background) on the page «Внешний вид и система» (appearance and system) offers «Сплошной» (solid; the default, the window as before), «Mica» and «Стекло (Acrylic)» (glass). With a material the sidebar and the background of the pages take it, and the cards with the settings stay opaque, their controls as readable as before. The setting is there from Windows 11 22H2 (build 22621) on. While the transparency effects are off in the Windows settings or a contrast theme is on, the window keeps its solid background, and it changes as soon as these settings change; a window that is not in front shows the material as a plain colour, as Windows draws it for every window.
- Wayland: a keyboard that also reports a mouse, such as Logitech MX Keys on a Unifying or Bolt receiver or a keyboard with a pointing stick, is corrected like any other keyboard. KeySwitch took such a keyboard for a mouse and let its keys pass: neither corrections nor switching the layout with Shift worked with it. Now its keys go through KeySwitch, and its pointer movements, wheel and buttons go on through a second virtual device, KeySwitch Virtual Pointer. Pointer settings a desktop keeps for each device apply to that device for such a keyboard.
- Windows: in the name field of a file dialog, such as Save As of Notepad in Windows 11, a word typed in the wrong layout is converted, and a tap of Shift switches the layout. KeySwitch asked the dialog's window for the layout, and that dialog drops such a request: the correction failed with «Приложение Notepad не подтвердило смену раскладки» (Notepad did not confirm the layout change) and the tap did nothing. The layout is now asked of the field with the focus, where Windows asks for it when the layout is switched with its own keys; a window whose field has not taken the layout within 80 ms is asked itself, once.
- The correction sound is heard in KDE Plasma under Wayland, where it was silent, and on every system a sound file of one's own can stand in for it: «Звуковой файл» (sound file) in the settings, with a button that picks the file and one that plays it at once and says why a file did not play. Linux plays the file through `pw-play`, `paplay` or libcanberra, Windows through `PlaySound`, macOS through `NSSound`. Windows plays WAV files only, so a file that is not one, a path without its drive or a path longer than 255 characters is refused with its reason before it plays. A file longer than five seconds stops after five, and a new correction stops the sound of the one before. With no file chosen, X11 rings the desktop's bell as before; under Wayland KeySwitch plays the bell of the sound theme, or a sound file of the system, or a short tone of its own, so GNOME under Wayland set to flash the window instead of a sound now gives a sound.

### Going back to 0.77.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings and install `KeySwitch-Setup-0.77.0-<architecture>.exe` from the [0.77.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.77.0).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.77.0`, then `sudo apt-mark hold keyswitch` so that the system does not update it again.
- Mac: replace the program with the 0.77.0 archive.

### Model

- The models are the ones of 0.74.0: the context model `context-v3-a87b3715a517`, the prefix model `prefix-v2-bf3dc28f8567` and the layout-intent model `intent-v1-8bccdf50b028`. Of a name joined by hyphens before a one-letter word, the context model now reads the part after the last hyphen.
