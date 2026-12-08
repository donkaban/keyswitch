# KeySwitch 0.79.0

## Русский

В этом выпуске KeySwitch в Windows не ждёт отпускания всех клавиш при быстром наборе, ждёт поле, которое показывает буквы с задержкой, и больше не теряет фразу перед курсором после смены раскладки и возврата курсора стрелками в конец текста.

### Файлы выпуска

- `KeySwitch-Setup-0.79.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.79.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.79.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.79.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.79.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.79.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.79.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.79.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.79.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: ранняя смена посреди слова больше не ждёт, пока отпустятся все клавиши, когда при быстром наборе клавиши нажимаются внахлёст: она срабатывает, как только отпущена клавиша, которой закончилось начало слова, даже если следующая буква уже нажата. Нажатые Shift, Ctrl или Alt по-прежнему её задерживают, а в окнах удалённых сеансов и виртуальных машин, которые получают клавиши по одной, она ждёт, как раньше.
- Когда браузер или редактор на Electron показывает последние набранные буквы с задержкой, ранняя смена ждёт поле столько, сколько задано в настройке «Ждать отстающее поле» (по умолчанию 300 мс), а не отказывается от смены. Если слово закончено раньше, чем поле его показало, оно решается на пробеле, как раньше.
- В поле, которое KeySwitch не может прочитать, слово, набранное после того, как курсор вернули в конец текста стрелкой вправо, снова исправляется. KeySwitch считает знаки, через которые проходят стрелки; когда после курсора ничего не осталось, а новое слово отделено пробелом, оно решается как любое другое, с ранней сменой и придержанным Enter. Если остановиться раньше конца, нажать стрелку вправо дальше конца, писать вплотную к прежнему слову, выделять Shift+стрелкой вправо или прыгать клавишами вверх, вниз, Home или End, следующее слово, как и раньше, остаётся как набрано: что стоит перед ним, там неизвестно.
- Смена раскладки по Alt+Shift или Ctrl+Shift и одиночное нажатие Shift, Ctrl или Alt больше не заставляют KeySwitch забыть фразу, набранную перед курсором в поле, которое он не может прочитать: следующее слово решается вместе с ней. Сочетание с другой клавишей (Ctrl+V), Ctrl+Alt и клавиша Windows по-прежнему её сбрасывают.

### Если нужно вернуться на 0.78.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.78.0-<архитектура>.exe` со [страницы выпуска 0.78.0](https://github.com/olegius88/keyswitch/releases/tag/v0.78.0).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.78.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.78.0.

### Модель

- Модели те же, что в 0.74.0: контекстная `context-v3-a87b3715a517`, префиксов `prefix-v2-bf3dc28f8567` и намерений `intent-v1-8bccdf50b028`.

## English

In this release KeySwitch on Windows no longer waits for every key to come up in fast typing, waits for a field that shows the letters late, and no longer forgets the phrase before the cursor after a layout switch or after the cursor is moved back to the end of the text with the arrows.

### Release files

- `KeySwitch-Setup-0.79.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.79.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.79.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.79.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.79.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.79.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.79.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.79.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.79.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: an early switch in the middle of a word no longer waits for every key to come up when keys overlap in fast typing: it runs as soon as the key that completed the start of the word comes up, even with the next letter already held. A held Shift, Ctrl or Alt still holds it back, and in windows of remote sessions and virtual machines that receive keys one by one it waits as before.
- When a browser or an editor built on Electron shows the last typed letters late, an early switch waits for the field as long as «Ждать отстающее поле» (wait for a lagging field) says, 300 ms by default, instead of giving up the switch. A word finished before the field shows it is decided at its space, as before.
- In a field KeySwitch cannot read, the word typed after moving the cursor back to the end of the text with the right arrow is corrected again. KeySwitch counts the characters the arrows pass; once none is left after the cursor and a space separates the new word, the word is decided as any other, an early switch and a held Enter included. Stopping before the end, pressing the right arrow past the end, typing right onto the previous word, selecting with Shift+Right or jumping with Up, Down, Home or End still leaves the next word as typed, because what stands before it is unknown there.
- Switching the layout with Alt+Shift or Ctrl+Shift, or pressing Shift, Ctrl or Alt alone, no longer makes KeySwitch forget the phrase typed before the cursor in a field it cannot read: the next word is decided with that phrase. A shortcut with another key (Ctrl+V), Ctrl+Alt and the Windows key still clear it.

### Going back to 0.78.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings and install `KeySwitch-Setup-0.78.0-<architecture>.exe` from the [0.78.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.78.0).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.78.0`, then `sudo apt-mark hold keyswitch` so that the system does not update it again.
- Mac: replace the program with the 0.78.0 archive.

### Model

- The models are the ones of 0.74.0: the context model `context-v3-a87b3715a517`, the prefix model `prefix-v2-bf3dc28f8567` and the layout-intent model `intent-v1-8bccdf50b028`.
