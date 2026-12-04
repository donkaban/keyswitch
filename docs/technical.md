# Технические подробности KeySwitch

[**Русский**](technical.md) · [English](technical.en.md)

Как устроены базовый распознаватель и модель KSLM, откуда исследовательский корпус и на какие первичные спецификации
опирается программа. Описание для пользователя — в [руководстве](user-guide.md), проверка, сборка и выпуск — в
[инструкции проверки](verification.md).

## Базовый распознаватель и модель KSLM

Следующее описание относится к базовому распознавателю, работающему без
вмешательства контекстной политики в режимах `off`/`shadow`. В `assist` поверх
его лексических признаков и решения работает отдельная контекстная модель;
сертификация KSLM не переносится на неё автоматически.

После пользовательских правил и жёстких защит допустимого исходного слова,
кода и адресов KSLM является единственным статистическим решением: применяется
только её откалиброванный trigger/direction-порог. Membership coverage и оценки
языковых моделей остаются диагностикой и не могут отменить положительное
решение уже сертифицированного порога. Отрицательное решение не передаётся
эвристике повторно. Детерминированный ансамбль используется только для коротких
токенов, отключённой модели или недоступного артефакта.

Линейный слой вызывается только когда хотя бы одна из двух нормализованных
интерпретаций содержит не менее 5 символов. Более короткие слова остаются у
детерминированных эвристик и пользовательских правил: это исключает наиболее
неоднозначный хвост из вероятностного решения, не отключая коррекцию целиком.
Trainer отбрасывает и deletion-опечатки, ставшие короче этого порога; тот же
порог записан в закреплённую hashes policy модели и проверяется тестами.

Настройка минимальной длины не блокирует узкий проверенный список исключений для
частотных двухбуквенных служебных слов; сейчас в него входит случай `ша` →
`if`. Исключение требует точного словарного совпадения целевой интерпретации и
как минимум стократного преимущества её частоты. Явная
ручная смена раскладки имеет более высокий приоритет и защищает всё следующее
слово, включая исправление по паузе и правила пользователя. После границы
слова обычное распознавание возобновляется. Повторное наблюдение раскладки,
которую движок только что установил, в пределах 1,5 секунды не создаёт новую
защиту как от внешней ручной смены. Явный выбор языка через меню сам включает
защиту следующего слова; `Pause` без доступного слова делает то же.
Переход в другую раскладку остаётся ручным.
При этом реальные двуязычные collision-пары длиной 3–4 из frozen Onboard
сохраняются только в safety-корпусе: они не обучают классификатор, но доказывают
работу предмодельной защиты допустимого исходного слова по всем trigger.

`layout_intent_v1.ksm` — первое поколение классификатора в контейнере KSLM
schema 4. Помимо int16-весов запечатанный файл (`model/intent_v1/`) хранит
отсортированные uint64-отпечатки точного membership символьных признаков в
независимом hash namespace, а не occupancy-bitset весовых buckets. Отпечатки
дают только диагностическое `coverage`, решения его не читают, поэтому в пакет
идёт та же модель без таблицы отпечатков: 4,7 МБ вместо 12,9 МБ. Loader проверяет schema, форму, сортировку, CRC32 и
SHA-256, ограничивает весь файл 14 MiB и безопасно отключает слой при любой
ошибке. Внутри этого лимита канонический embedded manifest ограничен 1 MiB,
payload — 12 MiB, а число точных membership-отпечатков — `2^20`.
Номера схем независимы: training config использует `schema_version: 13`, сам
контейнер — KSLM schema 4, а внешний публикационный `manifest.json` —
`schema_version: 2` (с v26 дополнительно фиксирует SHA-256 значений именованных
констант toolchain, `toolchain.constants_sha256`).

Offline-модель использует 2 097 152 hash-buckets и конфигурацию максимум на 64
эпохи с детерминированной ранней остановкой. Frozen EN/RU-лексиконы используются
целиком после фильтрации; `maximum_words_per_language` обязан быть равен нулю,
чтобы глобальное усечение до split не могло зависеть от held-out identity.
Offline trainer по умолчанию определяет доступные процессу logical CPU через
affinity и использует их все для извлечения признаков и независимого scoring.
`--workers N` ограничивает число worker-процессов, а `--workers 1` включает
однопроцессный диагностический режим. Результаты worker-ов собираются строго в
исходном порядке, поэтому число worker-ов не меняет порядок online FTRL и
байты кандидата. Сам online FTRL update остаётся последовательным: каждый его
шаг зависит от состояния, созданного предыдущим примером.
Feature schema v5 строится только
из исходного и альтернативного raw token: знаковых символьных 1–5-грамм,
направления, длины и trigger. Поля контекста, все поля `WordScore` и оценки
language model полностью игнорируются классификатором. Реальный краткий
контекст остаётся в консервативной эвристике детектора, где он не дублируется
в линейном score. Trainer вызывает тот же runtime extractor с теми же seed и
порядками n-грамм, поэтому train/serve feature parity точная. Train-only EN/RU
scorer остаётся отдельной проверяемой provenance-записью, но не является входом
классификатора. Разбиение физических сигнатур
закреплено namespace `keyswitch:intent-v28:physical-signature`. До генерации
строк candidate-фаза независимо помещает identity- и typo-сигнатуры с
владельцами из разных pre-sealed split/языков либо пересечением с
protected/safety токеном в quarantine. Sealed-test строки и их quarantine
строятся только после атомарной фиксации точного candidate SHA; при merge
удаляются test-сигнатуры, совпавшие со строками, quarantine или safety-данными
кандидата, а строки кандидата не меняются.

Schema 13 дополнительно подключает побайтно зафиксированный
`unknown-typo-development-v28.json`. Он был построен model-blind до обучения
из 5 000 EN и 5 000 RU неизвестных Hunspell-опечаток, а затем компактно
сохранён по одной записи на физическую сигнатуру. Независимый namespace ролей
детерминированно распределяет каждую языковую половину как 3 500/500/500/500
слов между train/development/calibration/threshold; test-роли у этого корпуса
нет. При загрузке trainer проверяет SHA-256 и размер файла, provenance обоих
Hunspell-словарей, физическую эквивалентность пары раскладок, уникальность,
точные размеры ролей и SHA-256 заново развёрнутых 120 000 симметричных строк.
Только train-роль получает закреплённый в config вес `3.0`, равный верхней границе
веса обычных частотных примеров; три оценочные роли сохраняют вес `1.0`.
Так критичные неизвестные опечатки не теряются на фоне частотного корпуса, но
оценка качества остаётся невзвешенной и не получает скрытой поблажки.
Полный post-merge аудит запрещает пересечения между ролями и с исходным
лексическим/safety-корпусом. Независимый v20 holdout использует другие
rank/choice namespaces и не участвует ни в обучении, ни в выборе порога.

Calibration, threshold и sealed test используют нейтральный контекст как
основной срез. Фиксированные непустые label-independent context-stress профили
дополнительно доказывают контекстную инвариантность feature schema v5: изменение
`context_delta` или `context_group` не должно менять vector, logit или решение,
а каждый профиль проходит те же per-trigger quality gates.

До открытия sealed test для каждого trigger совместно выбираются отдельные
EN→RU/RU→EN пороги; оба направленных operating curve обязаны содержать оба
label и в общем, и в typo-срезе. Агрегированный trigger-срез обязан пройти
полную selection policy с нейтральным контекстом: общие
precision не ниже 0,9995, recall не ниже 0,956 и specificity не ниже 0,999;
для typo-среза — тот же усиленный selection precision 0,9995, recall не ниже
0,91 и specificity не
ниже 0,999. Для 12 первичных selection-проверок FPR (шесть trigger × общий и
typo-срезы) применяется Bonferroni-коррекция: верхняя family-wise 95%-граница
Wilson использует per-comparison confidence 0,9958333333333333 и закреплённый
z-score 2,8652602385321333 и не должна превышать 0,001. Signed gate evidence
отдельно хранит метод, число сравнений, confidence, z-score и рассчитанную
границу; sealed test остаётся независимым и использует обычную 95%-границу
Wilson. Дополнительно training config schema 13 требует ноль false positive
на selection для каждого trigger — одновременно на общем и typo-срезе — и всё
равно требует усиленную family-wise Wilson-границу. Этот абсолютный бюджет
проверяется до materialization sealed test. После
направленного выбора schema 13 детерминированно выбирает на threshold split
наибольший общий calibrated-logit margin, при котором вся selection policy
остаётся выполненной. Margin ограничен закреплённым в config cap 2,0, зафиксированным до
v11 по model-blind unknown-typo development-корпусу. В schema 13 его frozen
сигнатуры уже имеют независимые роли, поэтому фактическое значение выбирается
только на их threshold-подмножестве, хранится для каждого trigger, а метрики
пересчитываются уже с ужесточёнными границами.
Sealed test в выборе margin не участвует. Для `pause` на selection действуют
recall 0,91 и typo recall 0,86, та же граница
0,001, а logit-порог каждого направления — как минимум на
0,5 выше самого строгого не-pause порога того же направления. Невыполнимая
selection policy завершает обучение до вычисления sealed test. Финальный
sealed test сохраняет независимые minimum precision 0,999, recall 0,95,
typo recall 0,90 и pause recall 0,90/0,85. Разница в precision и один
процентный пункт recall создают pre-seal запас переноса, но не ослабляют
закрытый gate. До
захвата seal также обязаны пройти safety-аудит и selection-veto;
затем trainer пробно сериализует и загружает KSLM тем же runtime-кодом, проверяя
числовые границы, quantization parity и лимиты payload/fingerprint. Safety-gate
проверяет фактическую production-политику с runtime guards; прямые ответы модели
и membership coverage остаются raw diagnostics и не являются gates.

Строгий evaluator отдельно запускает настоящий `LanguageDetector` в нейтральном
контексте и шести достижимых extrema контекстной арифметики (дельты от -2,05 до
+2,30) на sealed, sealed-typo, unknown-typo, safety и source-known срезах.
Каждый профиль обязан сохранять precision/specificity/Wilson-FPR, иметь не
больше суммарных false positives, чем fallback и neutral, и не ухудшать recall
сверх зафиксированной asymmetric policy. На конечных safety/source-known
наборах действует более сильный инвариант exact-zero: эти строки не должны
доходить до модели, а все unknown-typo строки должны до неё доходить.

KSLM schema 4 хранит отдельную монотонную Platt-калибровку для направлений EN→RU
и RU→EN и точный `threshold_logit` для каждой пары trigger/направление. Оба
калибратора обучаются только на calibration split и устраняют систематический
сдвиг между направлениями, не меняя порядок примеров внутри каждого из них.
Runtime выбирает порог по trigger и физическому направлению, затем сравнивает с
ним direction-calibrated logit напрямую; sigmoid-derived confidence порога
доступна только в диагностике и не используется для принятия решения. Frozen
external evaluation policy фиксирует размеры и SHA-256 Hunspell `.dic`/`.aff`
обоих языков, ожидаемые SHA-256 lexical-disjoint, unknown-typo-development и
независимого unknown-typo-holdout корпусов, минимум 5000 слов на язык и
канонический набор всех шести trigger. Holdout использует другой rank/choice
namespace и исключает sealed и development сигнатуры. V11 прошёл внутренние
gates, но был отклонён до независимого external holdout: strict-evaluator не
умел fail-closed индексировать новое семейство frozen `hunspell-unknown-*`
строк. Причина и точные хэши сохранены в `rejection-v11.json`. V12 исправил
индекс, но был отклонён: evaluator ошибочно построил базовый exclusion-index уже
после добавления development-корпуса и не смог воспроизвести его frozen
provenance. V13 исправил разделение доменов и дошёл до независимого holdout, но
получил 4 false positive из 10 000 на обычный trigger: Wilson upper 0,001028128
превысил лимит 0,001. Точные причины и хэши сохранены в `rejection-v12.json` и
`rejection-v13.json`. V14 заранее зафиксировал нулевой selection FP-бюджет,
ротировал все namespaces и прошёл независимую strict-проверку с 0 FP из 60 000
unknown-typo негативов. V15 повторил ротацию всех namespaces после перехода
trainer на многопроцессный backend и прошёл strict-проверку на новом holdout с
12 FP из 60 000 негативов (по 2 на trigger-срез, Wilson upper 0,000728996 при
лимите 0,001) и recall 0,96935. После переноса FTRL в нативное ядро v16 и v17 не
прошли pre-sealed gate: при нулевом FP-бюджете recall на threshold-split
составил 0,9479 и 0,9458 при минимуме 0,956, registry не создавался. V18 прошёл
внутренние gates и независимый holdout (5 FP из 60 000, recall 0,9425), но был
отклонён strict-gate `fallback_regression`: один false positive, внесённый
моделью относительно детерминированного fallback на 5 000-строчной
sealed-выборке; решение сохранено в `rejection-v18.json`. V19 снова не прошёл
pre-sealed gate (recall 0,9463), а v20 прошёл все внутренние gates, holdout (6
FP из 60 000, recall 0,9445) и 30 strict gates и стал текущим сертифицированным
артефактом. Ротация toolchain-bound namespace на v23 приняла кандидата
`intent-v1-b2a2ec8caa8d`, который стал следующим сертифицированным артефактом.
После перевода detector, intent-моделей и обучающих инструментов на именованные
константы из `src/keyswitch/constants` точный replay v23 на новом toolchain
воспроизвёл прежний артефакт, manifest и test-report побайтно, и namespace
ротировался дальше. V24 прошёл обучение, внутренние ворота и независимый
external holdout, но отклонён строгим gate `production_context_ensemble`;
решение сохранено в `rejection-v24.json`. V25 не прошёл выбор порога до захвата
seal: recall на selection составил 0,951688289 (у pause — 0,942078365) при
минимуме 0,956; решение сохранено в `rejection-v25.json`, registry не создавался
и sealed test не оценивался. V26 (`intent-v1-1a0edbe60e84`) и V27
(`intent-v1-cff4eaedc88a`) прошли все внутренние условия, независимый holdout и
полный набор из 30 строгих gates, но вместе с переобученной контекстной моделью
не сохранили критерий end-to-end на раскрытых наборах предложений: с V26 при
правке внутри слова восстановлено на одно предложение меньше, чем с 0.32.0 (17
390 против 17 391), с V27 при обычном наборе — 16 353 предложения против 16 367,
поэтому ни один не был выбран в пакет. V28 прошёл все внутренние условия,
независимый holdout и полный набор из 30 строгих gates, сохранил этот критерий
вместе с контекстной моделью и стал текущим сертифицированным артефактом. Файл
`holdout-v28-preseal.json` фиксирует SHA-256, namespaces, размеры и нулевые
пересечения до загрузки или оценки v20-модели; поля `model_loaded=false` и
`metrics_evaluated=false` делают эту фазу явной.

Manifest связывает SHA-256 config, frozen sources, trainer, external evaluator,
preseal generator/receipt, freezer development-корпуса, intent runtime, layouts,
language scorer и detector,
а также frozen hard-negative source и SHA-256 списка защищённых токенов,
с candidate/full dataset, обоими quarantine,
исключёнными test-сигнатурами и train-only scorer provenance. Receipt связывает
точный KSLM payload/runtime-параметры и публикуется через fsync-нутый временный
файл и атомарный no-replace hard link. Evaluator до валидного receipt не строит
sealed-test строки и не выводит их метрики, независимо от флага `--strict`.
После успешных gates report, artifact и manifest публикуются из заранее
записанных и синхронизированных временных файлов именно в таком порядке;
manifest служит последним commit marker, а ошибка процесса откатывает уже
заменённые файлы. Точная процедура двух независимых запусков и побайтного
сравнения всех трёх результатов приведена в
[карточке модели](../model/intent_v1/MODEL_CARD.md#воспроизводимость).
Порядок выпуска нового кандидата описан в [цикле обучения](model-cycle.md#модель-намерений).

## Исследовательский корпус Tatoeba

Отдельный расширенный исследовательский корпус использует публичный CC0-экспорт
Tatoeba; происхождение, ограничения и лицензии числового словарного кэша
описаны в [model/context_v2/sources/README.md](../model/context_v2/sources/README.md).
Он не заменяет лицензию Onboard или проекта и не входит в runtime как словарь.

## Первичные спецификации

- [Google Research: FTRL-Proximal](https://research.google/pubs/ad-click-prediction-a-view-from-the-trenches/)
  — алгоритм offline-обучения разреженной линейной модели;
- [AISTATS/PMLR: Beta calibration](https://proceedings.mlr.press/v54/kull17a.html)
  — первичный источник об альтернативной калибровке бинарных классификаторов;
  Layout Intent v1 использует более простой Platt-вариант на отдельной выборке;
- [ACL Anthology: символьные n-граммы для коротких сегментов](https://aclanthology.org/L10-1193/)
  — исследование n-граммного распознавания короткого текста;
- [Microsoft LowLevelKeyboardProc](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc)
  — низкоуровневый клавиатурный hook и обязательный цикл сообщений;
- [Microsoft SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)
  — синтетический ввод и ограничение UIPI;
- [Microsoft ToUnicodeEx](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-tounicodeex)
  — преобразование виртуальной клавиши с выбранной раскладкой;
- [Microsoft Run and RunOnce keys](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)
  — пользовательский автозапуск после входа в Windows;
- [X.Org RECORD Extension Library](https://www.x.org/releases/current/doc/libXtst/recordlib.pdf)
  — создание контекста и получение событий;
- [X.Org XTEST Extension Library](https://www.x.org/releases/current/doc/libXtst/xtestlib.pdf)
  — воспроизведение KeyPress/KeyRelease;
- [X.Org XKB Library Specification](https://www.x.org/releases/current/doc/libX11/XKB/xkblib.html)
  — группы, уровни Shift и преобразование keycode в keysym;
- [Freedesktop Autostart Specification](https://specifications.freedesktop.org/autostart/0.5/)
  — пользовательский файл `~/.config/autostart/*.desktop`;
- [Freedesktop StatusNotifierItem](https://specifications.freedesktop.org/status-notifier-item/latest-single/)
  — интеграция значка с панелью;
- [Canonical DBusMenu interface](https://sources.debian.org/src/libdbusmenu/18.10.20180917~bzr492%2Brepack1-2/libdbusmenu-glib/dbus-menu.xml/)
  — нативное всплывающее меню системного индикатора;
- [официальные release notes Ubuntu 26.04 LTS](https://documentation.ubuntu.com/release-notes/26.04/).
